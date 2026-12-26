//! Stream only changed strips to the persistent canvas texture. The main
//! world never asks Bevy to re-allocate a 2400 × 1600 image per frame.
use crate::render::Patch;
use bevy::{
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{Extent3d, Origin3d, TexelCopyBufferLayout},
        renderer::RenderQueue,
        texture::GpuImage,
    },
};
use std::sync::Arc;

#[derive(Clone, Default, Resource, ExtractResource)]
pub struct Upload {
    pub image: AssetId<Image>,
    pub patches: Arc<Vec<Patch>>,
    pub seq: u64,
}

pub struct UploadPlugin;
impl Plugin for UploadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Upload>()
            .add_plugins(ExtractResourcePlugin::<Upload>::default());
        app.sub_app_mut(RenderApp)
            .add_systems(Render, write.in_set(RenderSystems::PrepareResources));
    }
}
fn write(
    upload: Res<Upload>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
    mut last: Local<u64>,
) {
    if upload.seq == *last {
        return;
    }
    let Some(image) = images.get(upload.image) else {
        return;
    };
    for patch in upload.patches.iter() {
        let mut dst = image.texture.as_image_copy();
        dst.origin = Origin3d {
            x: patch.x as u32,
            y: patch.y as u32,
            z: 0,
        };
        queue.write_texture(
            dst,
            &patch.rgba,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((patch.w * 4) as u32),
                rows_per_image: None,
            },
            Extent3d {
                width: patch.w as u32,
                height: patch.h as u32,
                depth_or_array_layers: 1,
            },
        );
    }
    *last = upload.seq;
}
