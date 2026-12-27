//! Timelapse of the dry print. Timing is assigned before spatial binning so
//! tiles that omit parts of a long path still agree on the nib position.
use super::{Mark, PIECES, Print, TILE, Vec2, W, proof_device};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const FPS: u32 = 60;
const SECONDS: u32 = 32;
const WIDTH: u32 = 2160;
pub(in crate::gpu) const DURATION: f32 = SECONDS as f32;

pub(in crate::gpu) fn progress(seconds: f32) -> f32 {
    ((seconds - 0.3) / (DURATION - 2.3)).clamp(0., 1.)
}
const PASS_ROWS: usize = 3;
pub(super) const PITCH: f32 = (PASS_ROWS * TILE) as f32;

pub(super) struct Motion {
    pub intervals: Vec<[f32; 4]>,
    weight: f32,
}

impl Motion {
    fn line(m: &Mark) -> Self {
        let mut length = 0.;
        let mut intervals: Vec<_> = m
            .points
            .windows(2)
            .map(|e| {
                let from = length;
                length += e[0].distance(e[1]);
                [from, length, 0., 0.]
            })
            .collect();
        for s in &mut intervals {
            s[0] /= length;
            s[1] /= length;
        }
        // More screen time for structural outlines than for light construction lines.
        let mut weight = 0.33 + (length / 450.).sqrt() * (0.48 + m.width.min(14.) * 0.105);
        if m.width < 2.5 && (m.ink >> 16) > 90 {
            weight *= 0.42;
        }
        Self { intervals, weight }
    }

    fn wash(m: &Mark) -> Self {
        // Clip the polygon edges to each broad swath, then traverse its
        // horizontal extent. Reverse direction on successive passes.
        let mut distance = 0.;
        let mut intervals = Vec::new();
        for i in 0..super::NY.div_ceil(PASS_ROWS) {
            let y = i as f32 * PITCH;
            let mut lo = W;
            let mut hi = 0f32;
            for e in m.points.windows(2) {
                let (a, b) = (e[0], e[1]);
                if a.y.max(b.y) < y - 10. || a.y.min(b.y) > y + PITCH + 10. {
                    continue;
                }
                for bound in [y - 10., y + PITCH + 10.] {
                    let t = if a.y == b.y {
                        f32::from(bound > a.y)
                    } else {
                        ((bound - a.y) / (b.y - a.y)).clamp(0., 1.)
                    };
                    let x = a.lerp(b, t).x;
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            let from = distance;
            distance += (hi - lo).max(0.);
            if i % 2 != 0 {
                std::mem::swap(&mut lo, &mut hi);
            }
            intervals.push([from, distance, lo, hi]);
        }
        for s in &mut intervals {
            s[0] /= distance;
            s[1] /= distance;
        }
        let weight = 1.3 + 3.7 * (distance / 1000.).sqrt();
        Self { intervals, weight }
    }
}

pub(super) fn schedule(marks: &[Mark]) -> Vec<Motion> {
    let mut motion: Vec<_> = marks
        .iter()
        .map(|m| {
            if m.width == 0. {
                Motion::wash(m)
            } else {
                Motion::line(m)
            }
        })
        .collect();
    let total = motion.iter().map(|m| m.weight).sum::<f32>();
    let mut cursor = 0.;
    for m in &mut motion {
        let start = cursor / total;
        cursor += m.weight;
        let end = cursor / total;
        for s in &mut m.intervals {
            s[0] = start + s[0] * (end - start);
            s[1] = start + s[1] * (end - start);
        }
    }
    motion
}

pub fn animate(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let (d, q) = proof_device()?;
    for piece in &PIECES {
        let w = WIDTH;
        let h = (piece.extent().y / W * w as f32 * 0.5).round() as u32 * 2;
        let mut print = Print::new(&d, piece, w, h);
        let step = piece.extent() / Vec2::new(w as f32, h as f32);
        let staging = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Animation frame"),
            size: print.out.size(),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let path = dir.join(format!("{}.mp4", piece.name));
        let temp = dir.join(format!(".{}-{}.mp4", piece.name, std::process::id()));
        let mut encoder = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s:v",
                &format!("{w}x{h}"),
                "-r",
                &FPS.to_string(),
                "-i",
                "pipe:0",
                "-an",
                "-vf",
                "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "14",
                "-threads",
                "8",
                "-movflags",
                "+faststart",
            ])
            .arg(&temp)
            .stdin(Stdio::piped())
            .spawn()?;
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let mut pipe = encoder.stdin.take().unwrap();
            let mut frame = Vec::new();
            for i in 0..FPS * SECONDS {
                // Short blank lead-in and a two second hold on the exact dry proof.
                let progress = progress(i as f32 / FPS as f32);
                if i == 0 || (progress > 0. && print.progress < 1.) {
                    print.progress = progress;
                    let mut enc = d.create_command_encoder(&Default::default());
                    print.draw(&q, &mut enc, piece, [w, h], Vec2::ZERO, step);
                    enc.copy_buffer_to_buffer(&print.out, 0, &staging, 0, staging.size());
                    q.submit([enc.finish()]);
                    let slice = staging.slice(..);
                    let (tx, rx) = std::sync::mpsc::channel();
                    slice.map_async(wgpu::MapMode::Read, move |r| {
                        let _ = tx.send(r);
                    });
                    d.poll(wgpu::PollType::wait_indefinitely())?;
                    rx.recv()??;
                    frame.clear();
                    frame.extend_from_slice(&slice.get_mapped_range());
                    staging.unmap();
                }
                pipe.write_all(&frame)?;
                if i % (FPS * 8) == 0 {
                    println!("{} · {} s", piece.name, i / FPS);
                }
            }
            Ok(())
        })();
        let status = encoder.wait()?;
        if result.is_err() || !status.success() {
            let _ = std::fs::remove_file(temp);
            result?;
            return Err(format!("ffmpeg failed with {status}").into());
        }
        std::fs::rename(temp, &path)?;
        println!("{w} × {h} · {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_covers_all_paths_without_gaps() {
        assert_eq!(progress(0.), 0.);
        assert_eq!(progress(DURATION - 2.), 1.);
        for piece in &PIECES {
            let marks = piece.marks();
            let mut cursor = 0.;
            for (m, motion) in marks.iter().zip(schedule(&marks)) {
                if m.width > 0. {
                    assert_eq!(motion.intervals.len(), m.points.len() - 1);
                }
                for [start, end, _, _] in motion.intervals {
                    assert!((start - cursor).abs() < 1e-6 && end >= start);
                    cursor = end;
                }
            }
            assert!((cursor - 1.).abs() < 1e-6);
        }
    }

    #[test]
    fn speed_along_a_polyline_is_independent_of_point_spacing() {
        let mark = Mark {
            ink: 0,
            width: 3.,
            points: vec![Vec2::ZERO, Vec2::X, Vec2::new(1., 3.)],
        };
        let motion = Motion::line(&mark);
        assert_eq!(motion.intervals[0][1], 0.25);
        assert_eq!(motion.intervals[1][0], 0.25);
    }
}
