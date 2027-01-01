// Dry optical model. Coordinates in the recipe are converted to millimetres
// before evaluating surface texture, so strips and zoom views stay registered.
struct View { frame:vec4f, sheet:vec4f, stock:vec4f }
@group(0) @binding(0) var<uniform> ctl:View;
@group(0) @binding(1) var<storage,read> tiles:array<vec2u>;
@group(0) @binding(2) var<storage,read> spans:array<vec4u>;
struct Edge { ends:vec4f, timing:vec4f }
@group(0) @binding(3) var<storage,read> edges:array<Edge>;
@group(0) @binding(5) var<storage,read> passes:array<vec4f>;
@group(0) @binding(4) var<storage,read_write> pixels:array<u32>;
fn sun()->vec3f{return normalize(vec3f(-0.46,-0.54,0.7));}
fn pair(p:vec2f)->vec2f{return vec2f(noise(p),noise(p+vec2f(19.,31.)))-0.5;}
fn wash(p:vec2f,c:vec3f)->vec3f{
    // Bands follow curved marker passes. Edge overlap varies with direction.
    var uv=vec2f((p.x-1328.)/(1.+0.00000033*(p.y-1770.)*(p.y-1770.)),p.y);
    if c.r>200. {uv=vec2f(p.y+0.56*p.x,p.x);}
    else if c.r>44. && c.g<90. {
        uv=vec2f(p.y-0.59*abs(p.x-1320.),p.x);
        if p.y>1200. && p.y<2450. {uv=mix(uv,vec2f(p.x,p.y),smoothstep(1200.,1700.,p.y));}
    }
    let drift=uv.x+37.*(noise(p*0.004)-0.5)+7.*(noise(p*0.013)-0.5);
    let lane=noise(vec2f(drift/43.,uv.y/700.))-0.5;
    let overlap=noise(vec2f(drift/10.,uv.y/350.))-0.5;
    let brush=noise(vec2f(drift/19.,uv.y/160.))-0.5;
    let stain=0.085*lane+0.048*brush+0.030*overlap+0.057*(noise(p/140.)-0.5)+0.033*(noise(p/46.)-0.5);
    let load=select(vec3f(0.82,1.30,1.10),vec3f(1.94,0.92,1.32),c.g>c.b);
    return c/255.+stain*select(load,vec3f(0.18,0.48,1.93),c.r>200.);
}
// Adjacent chisel passes overlap. Follow a slightly wavering track and
// round the tip where the active pass meets untouched paper.
fn deposited(p:vec2f, mark:vec4f)->f32 {
    let t=ctl.stock.y;
    if t>=mark.y {return 1.;}
    if t<=mark.x {return 0.;}
    let pitch=ctl.stock.z;
    let y=p.y+14.*(noise(p/193.)-0.5)+4.*(noise(p/24.)-0.5);
    let row=u32(max(0.,floor(y/pitch)));
    var amount=0.;
    for(var i=max(0,i32(row)-1);i<=i32(row)+1;i++) {
        let dy=abs(y-(f32(i)+0.5)*pitch);
        if dy>pitch*0.58 {continue;}
        let lane=passes[u32(mark.z)+u32(i)];
        if t<=lane.x {continue;}
        let fraction=clamp((t-lane.x)/max(1.e-8,lane.y-lane.x),0.,1.);
        let dx=sign(lane.w-lane.z)*(p.x-mix(lane.z,lane.w,fraction));
        let tip=dx+0.006*dy*dy-10.;
        let d=max(dy-pitch*0.54,select(tip,-pitch,t>=lane.y));
        amount=max(amount,1.-smoothstep(-3.,3.,d));
    }
    return amount;
}
fn artwork(p:vec2f,stock:vec3f,fibre:vec2f,aa:f32)->vec3f{
    let bin=tiles[u32(p.y/32.)*83u+u32(p.x/32.)];
    let slow=pair(p/42.);
    let fast=pair(p/6.);
    let hand=slow*2.7+fast*0.92;
    let pressure=noise(p/19.)-0.5;
    var col=stock;
    for(var j=bin.x;j<bin.y;j++){
        let item=spans[j];
        let width=bitcast<f32>(item.w);
        let fill=width==0.;
        let nib=smoothstep(0.,10.,width);
        let q=p+hand*(0.41+nib)+fibre*(0.55+0.58*nib);
        // A broad marker can run beyond a technical stroke.
        let samplePos=select(q,q+slow*4.3+fast*1.55,fill);
        var inside=false;
        var dist2=1.e8;
        for(var k=item.x;k<item.y;k++){
            let edge=edges[k].ends;
            var d=edge.zw-edge.xy;
            if !fill && ctl.stock.y<1. {
                let times=edges[k].timing.xy;
                if ctl.stock.y<=times.x {continue;}
                if ctl.stock.y<times.y {
                    d*=(ctl.stock.y-times.x)/(times.y-times.x);
                }
            }
            let v=samplePos-edge.xy;
            if fill && (edge.y>samplePos.y)!=(edge.w>samplePos.y) {
                if v.x<v.y*d.x/d.y {inside=!inside;}
            }
            let r=v-d*clamp(dot(v,d)/dot(d,d),0.,1.);
            dist2=min(dist2,dot(r,r));
        }
        let rgb=vec3f(vec3u(item.z>>16u,item.z>>8u,item.z)&vec3u(255u));
        let radius=0.5*width*(1.+0.20*pressure+0.10*fast.x);
        let dist=select(sqrt(dist2)-radius,select(sqrt(dist2),-sqrt(dist2),inside),fill);
        let spread=max(aa,select(min(0.53+0.29*width,1.7+1.0*nib),3.2,fill));
        if dist>=spread {continue;}
        var cover=1.-smoothstep(-spread,spread,dist);
        if fill {
            var dye=wash(q,rgb);
            if rgb.r<75. && rgb.g>147. && rgb.b<110. {
                // In the mixed region, raised fibres retain flecks of the first pass.
                let exposure=smoothstep(0.48,1.06,noise(p*0.91)+0.36*fibre.x);
                dye+=vec3f(0.205,0.088,-0.040)*(exposure-0.19);
            }
            // Reserve later shapes on the paper, even where the underlying
            // recipe uses a single large polygon for several visible regions.
            if ctl.stock.y<1. {dye=mix(stock,dye,deposited(samplePos,edges[item.x].timing));}
            col=mix(col,dye,cover);
        } else {
            // Narrow strokes lose contact intermittently as the tip lifts.
            let contact=clamp(0.90+0.6*pressure+0.36*slow.x+0.18*fast.x,0.18,1.);
            cover*=mix(contact,1.,smoothstep(0.8,4.,width));
            let ink=rgb/255.;
            let line=1.-smoothstep(9.,18.,width);
            let dry=noise(p*1.2)+fibre.x*0.4;
            let skip=smoothstep(0.56,1.03,dry);
            cover*=1.-line*(0.042+skip*0.15);
            if ctl.stock.w>0.5 {
                // Opaque pale pigment catches on raised cotton. A fresh pass
                // covers more of the dark stock where the nib presses firmly.
                let load=1.-ink.r;
                let ivory=vec3f(0.955,0.941,0.902);
                let broken=smoothstep(0.51,0.99,dry+0.29*slow.y);
                let lift=smoothstep(0.46,0.79,0.72*slow.x+pressure+0.31*fast.y);
                let amount=cover*load*(1.-broken*mix(0.42,0.055,nib))*(1.-0.95*lift*(1.-nib));
                col=mix(col,ivory,amount);
                continue;
            }
            let under=mix(vec3f(1.),col/stock,0.20);
            let sunken=vec3f(0.018*line*(pressure+fibre.y));
            col=mix(col,ink*under+sunken,cover);
        }
    }
    return col;
}
@compute @workgroup_size(8,8)
fn print_sheet(@builtin(global_invocation_id) id:vec3u) {
    let size=vec2u(ctl.frame.xy);
    if any(id.xy>=size){return;}
    let uv=ctl.sheet.xy+(vec2f(id.xy)+0.5)*vec2f(ctl.frame.z,ctl.sheet.z);
    let index=id.y*size.x+id.x;
    if any(uv<vec2f(0.))||uv.x>=2656.||uv.y>=ctl.sheet.w {
        pixels[index]=0xff262322u;return;
    }
    let bands=ctl.stock.x==2400.;
    let p=uv*ctl.frame.w;
    let ivory=ctl.stock.w>0.5;
    let stock=select(select(vec3f(247.,243.,237.),vec3f(243.,236.,229.),bands),vec3f(10.,11.,23.),ivory)/255.;
    let offset=vec2f(grain(p+vec2f(8.,6.)),grain(p+vec2f(3.,9.)));
    let fibre=offset*1.8+pair(p*30.)*0.56;
    let aa=max(0.23,0.71*max(ctl.frame.z,ctl.sheet.z));
    var col=artwork(uv,stock,fibre,aa);
    if bands {
        // Soft, ragged ends of the alcohol-marker sweeps.
        let u=uv+6.4*pair(uv*0.021)+3.2*pair(uv*0.094)+2.15*fibre;
        let corner=abs(u-vec2f(1318.,1878.))-vec2f(1016.,1577.);
        col=mix(col,stock,smoothstep(-1.6,1.6,max(corner.x,corner.y)));
    }
    let q=p+0.083*vec2f(noise(p*3.7),noise(p*4.5));
    let fine=1.-smoothstep(0.012,0.044,ctl.frame.z*ctl.frame.w);
    let fluff=lint(q,vec2f(0.287,0.958),0.89,17u)+0.85*lint(q,vec2f(0.47,0.883),0.49,61u)
          +0.84*lint(q,vec2f(0.93,0.368),0.37,917u)+0.68*lint(q,vec2f(-0.76,0.65),0.31,237u);
    let h=tooth(p);
    let relief=h-tooth(p+vec2f(0.015,0.022));
    let speckle=noise(p*45.)-0.5;
    let clumps=noise(vec2f(q.x*2.8,(q.y-0.27*q.x)*6.1))-0.5;
    let paper=0.059*grain(p)+0.077*relief+0.033*(h-0.99)+fine*(0.050*fluff+0.043*speckle)
             +0.074*clumps+0.047*(noise(p*1.95)-0.5);
    let density=clamp(length(stock-col)*1.08,0.,1.);
    let ink=0.10*offset.y+0.062*(noise(q*19.)-0.5)+0.069*speckle;
    let brightness=select(1.12,0.92,bands);
    if ivory {
        let scatter=paper*(0.26+0.57*density)+0.68*ink*density;
        pixels[index]=pack4x8unorm(vec4f(col+scatter,1.));
        return;
    }
    let toothLight=paper*brightness+ink*density;
    let colour=col+toothLight*mix(vec3f(1.),vec3f(0.3,0.6,1.46),smoothstep(0.8,0.95,col.r)*density);
    pixels[index]=pack4x8unorm(vec4f(colour,1.));
}
