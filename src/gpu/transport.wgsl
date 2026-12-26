// Coordinates are in mm, with depth positive from the writing face.
// Each cell carries the equivalent liquid height in µm over 30 x 30 µm.
const W = 1200u;
const H = 800u;
const Z = 32u;
const AREA = 960000u;
const TILES = 15000u;
const PITCH = 0.030;
const DT = 1.0/120.0;

struct Controls {
    stock: vec4f,     // thickness µm, sizing, RH, tooth
    frame: vec4u,     // doses, output width, main height, section height
    camera: vec4f,    // centre xy, visible width, depth of clipping plane
    horiz: vec4f,     // camera right, view mode
    vert: vec4f,      // camera down, diagnostic channel
    probe: vec4f,     // centre xy, section width, light intensity
    light: vec4f,     // direction, warmth
    view: vec4f,      // display aspect, window shade, reuse lens and section hits
}
struct Ink { a:vec4f, b:vec4f } // water, alcohol, six mobile colours
struct Dose { id:vec4u, ink:Ink }
struct Tiles {
    count:atomic<u32>,
    ny:u32,
    nz:u32,
    flags:array<atomic<u32>,15000>,
    ids:array<u32,15000>,
}
@group(0) @binding(0) var<uniform> ctl:Controls;
@group(0) @binding(1) var<storage,read_write> src:array<Ink>;
@group(0) @binding(2) var<storage,read_write> dst:array<Ink>;
// Bound water, cumulative evaporation, six attached colours.
@group(0) @binding(3) var<storage,read_write> fixed:array<Ink>;
@group(0) @binding(4) var<storage,read_write> fibres:array<vec2u>;
@group(0) @binding(5) var<storage,read_write> now:Tiles;
@group(0) @binding(6) var<storage,read_write> later:Tiles;
@group(0) @binding(7) var<storage,read> doses:array<Dose>;
@group(0) @binding(8) var<storage,read_write> pixels:array<u32>;

fn hash(n:u32)->u32 {
    var h=n*0x9e3779b9u;
    h=(h^(h>>16u))*0x7feb352du;
    h=(h^(h>>15u))*0x846ca68bu;
    return h^(h>>16u);
}
fn rand(n:u32)->f32 {return f32(hash(n)>>8u)*(1./16777216.);}
fn idx(p:vec3u)->u32 {return p.x+W*p.y+AREA*p.z;}
fn valid(p:vec3i)->bool {return all(p>=vec3i(0)) && all(p<vec3i(1200,800,32));}
fn dz()->f32 {return ctl.stock.x*0.001/f32(Z);}
fn shapeOf(bits:u32)->vec4f {
    return unpack4x8snorm(bits)*vec4f(3.5,3.5,2.45,1.);
}
fn shear(t:f32,layer:u32)->f32 {
    let phase=rand(layer+193u)*42.;
    return t*(rand(layer+37u)-0.5)*1.20 + 1.8*sin(t*0.073+phase)+0.48*sin(t*0.24+phase);
}
// Each layer is a sheared lattice of continuous ribbons. The integer
// carry gives reciprocal links and the fractional part offsets the mesh.
@compute @workgroup_size(8,8)
fn weave(@builtin(global_invocation_id) p:vec3u) {
    let axis=hash(p.z+9u)&1u;
    let t=f32(select(p.x,p.y,axis==1u));
    let h=shear(t,p.z);
    let shift=i32(floor(h));
    let lane=u32(i32(select(p.y,p.x,axis==1u))-shift);
    let strand=hash(lane+75137u*p.z);
    let phase=rand(strand)*100.;
    // Individual wandering paths are allowed to cross in projection.
    let wiggle=1.85*sin(phase+t*(0.16+0.16*rand(strand+29u)))+0.78*sin(1.53*phase+t*0.18)+0.12*sin(t*0.72+phase);
    let offset=fract(h)-0.5+wiggle;
    let height=1.32*sin(t*0.24+phase*0.61)+0.95*sin(t*0.086+2.*phase);
    let raw=f32(p.z)+height;
    let level=abs(31.-abs(raw-31.))-f32(p.z);
    let radius=0.0075+0.0026*rand(strand+71u)+0.0017*sin(t*0.47+phase);
    let off=select(vec2f(0.,offset),vec2f(offset,0.),axis==1u);
    let m=i32(floor(shear(t-1.,p.z)))-shift;
    let n=i32(floor(shear(t+1.,p.z)))-shift;
    let bits=axis | (u32(m+1)<<1u) | (u32(n+1)<<3u) | (strand&0xffffff00u);
    fibres[idx(p)]=vec2u(pack4x8snorm(vec4f(off/3.5,level/2.45,radius/0.012)),bits);
}
fn along(bits:u32,sign:i32)->vec2i{
    let d=i32((bits>>select(1u,3u,sign>0))&3u)-1;
    return select(vec2i(sign,d),vec2i(d,sign),(bits&1u)!=0u);
}
fn wake(xy:vec2i,initial:bool){
    if any(xy<vec2i(0)) || any(xy>=vec2i(150,100)) {return;}
    let id=u32(xy.x+xy.y*150);
    if initial {
        if atomicExchange(&now.flags[id],1u)==0u {now.ids[atomicAdd(&now.count,1u)]=id;}
    }else{
        if atomicExchange(&later.flags[id],1u)==0u {later.ids[atomicAdd(&later.count,1u)]=id;}
    }
}
@compute @workgroup_size(64)
fn deposit(@builtin(global_invocation_id) p:vec3u) {
    if p.x>=ctl.frame.x {return;}
    let d=doses[p.x];
    let i=d.id.x;
    let cell=vec2i(vec2u(i%W,(i%AREA)/W));
    let a=src[i];
    let tooth=clamp(1.+(rand(i+827u)-0.5)*0.44*ctl.stock.w,0.4,1.6);
    let scale=select(tooth/(1.+(a.a.x+a.a.y)/65.),1.,d.id.y!=0u);
    src[i]=Ink(a.a+d.ink.a*scale,a.b+d.ink.b*scale);
    let tile=cell/8;
    // Also schedule neighbouring recipients on the very first step.
    for(var y=-1;y<=1;y++){for(var x=-1;x<=1;x++){wake(tile+vec2i(x,y),true);}}
}
fn volume(f:Ink)->f32 {return f.a.x+f.a.y;}
fn carry(a:Ink,b:Ink,ca:f32,cb:f32,k:f32)->Ink{
    let va=volume(a);
    let vb=volume(b);
    let q=k*min(ca,cb)*(vb/cb-va/ca);
    let ratio=q/max(select(va,vb,q>0.),0.00000001);
    return Ink(select(a.a,b.a,q>0.)*ratio,select(a.b,b.b,q>0.)*ratio);
}
fn capacity(i:u32)->f32 {
    return (ctl.stock.x-200.)/32.*(0.78+0.44*rand(i+11u));
}
var<workgroup> wet:atomic<u32>;
@compute @workgroup_size(8,8)
fn transport(@builtin(workgroup_id) group:vec3u,@builtin(local_invocation_id) local:vec3u){
    let tile=now.ids[group.x];
    if group.y==0u && local.x==0u && local.y==0u {pixels[DIRTY+tile]=1u;}
    let base=vec2u(tile%150u,tile/150u);
    let p=vec3u(base*8u+local.xy,group.y);
    let i=idx(p);
    let f=src[i];
    let cap=capacity(i);
    let shape=fibres[i];
    let off=shapeOf(shape.x);
    var net=Ink(vec4f(0.),vec4f(0.));
    let transverse=select(vec2i(0,1),vec2i(1,0),(shape.y&1u)!=0u);
    for(var edge=0;edge<6;edge++){
        let sign=select(-1,1,(edge&1)==1);
        var delta=vec3i(0,0,sign);
        if edge<2 {delta=vec3i(along(shape.y,sign),0);}
        else if edge<4 {delta=vec3i(transverse*sign,0);}
        let other=vec3i(p)+delta;
        if !valid(other){continue;}
        let j=idx(vec3u(other));
        let b=src[j];
        let vol=volume(f)+volume(b);
        if vol<0.00002 {continue;}
        let alc=(f.a.y+b.a.y)/vol;
        let gap=shapeOf(fibres[j].x)-off;
        let dist=(vec3f(delta)+gap.xyz)*vec3f(PITCH,PITCH,dz());
        let len2=dot(dist,dist);
        let size=ctl.stock.y*(1.-0.84*alc);
        var k=0.108*min(1.,PITCH*PITCH/len2);
        if edge>=2 { k=0.023*clamp(0.001/len2,0.12,1.); }
        if edge>=4 {
            // The narrowest interlayer gaps wick fastest. Each side
            // computes precisely the same conductance for a given bond.
            let radius=0.012*(off.w+shapeOf(fibres[j].x).w);
            let throat=clamp(radius*radius/max(len2,0.00001),0.18,1.);
            k=0.30*(0.30+0.70*throat)*min(1.,0.000245/(dz()*dz()));
        }
        k*=1.-size*select(0.33,0.74,min(p.z,vec3u(other).z)==0u);
        let flow=carry(f,b,cap,capacity(j),k);
        net.a+=flow.a;
        net.b+=flow.b;
    }
    var g=Ink(max(vec4f(0.),f.a+net.a*vec4f(1.,1.,0.19,0.86)),max(vec4f(0.),f.b+net.b*0.98));
    var bound=fixed[i];
    let v=volume(g);
    if v>0. {
        let alc=g.a.y/v;
        let uptake=min(g.a.x,max(0.,1.-bound.a.x/(cap*0.30))*g.a.x*DT*0.38);
        g.a.x-=uptake;
        bound.a.x+=uptake;
        let wetness=min(1.,v/cap);
        let bind=DT*(g.a.zw*vec2f(9.5,0.85)-bound.a.zw*vec2f(0.,0.58*(1.-alc)*wetness));
        let dye=DT*(g.b*0.28-bound.b*(2.3*alc*wetness));
        g.a.z-=bind.x; g.a.w-=bind.y;
        bound.a.z+=bind.x;bound.a.w+=bind.y;
        g.b-=dye;bound.b+=dye;
        let air=0.008+0.992*exp(-f32(min(p.z,31u-p.z))*1.48);
        let lost=min(g.a.xy,DT*air*vec2f(3.2*(1.-ctl.stock.z)*(1.-alc),11.*alc));
        g.a.x-=lost.x;g.a.y-=lost.y;
        bound.a.y+=lost.x+lost.y;
    }
    if volume(g)<0.00002 {
        bound.a.z+=g.a.z;bound.a.w+=g.a.w;bound.b+=g.b;
        bound.a.y+=volume(g);
        g=Ink(vec4f(0.),vec4f(0.));
    }
    let dry=min(bound.a.x,DT*(1.-ctl.stock.z)*(0.007+0.19*bound.a.x));
    bound.a.x-=dry;bound.a.y+=dry;
    fixed[i]=bound;
    dst[i]=g;
    // Keep an extra step so both ping-pong histories are dry before sleep.
    if volume(f)+volume(g)+bound.a.x>0. {atomicOr(&wet,1u);}
    workgroupBarrier();
    if local.x==0u && local.y==0u && atomicLoad(&wet)!=0u {
        for(var y=-1;y<=1;y++){for(var x=-1;x<=1;x++){wake(vec2i(base)+vec2i(x,y),false);}}
    }
}
// Headless verification only. Sum columns without atomics or quantization.
@compute @workgroup_size(64)
fn audit(@builtin(global_invocation_id) p:vec3u){
    if p.x>=W {return;}
    var a=vec4f(0.);
    var b=vec4f(0.);
    var loss=0.;
    for(var y=0u;y<H;y++){
        let i=idx(vec3u(p.x,y,p.y));
        let f=src[i];let g=fixed[i];
        a+=f.a+vec4f(g.a.x,0.,g.a.zw);
        b+=f.b+g.b;loss+=g.a.y;
    }
    let o=(p.x+p.y*W)*9u;
    for(var k=0u;k<4u;k++){
        pixels[o+k]=bitcast<u32>(a[k]);pixels[o+k+4u]=bitcast<u32>(b[k]);
    }
    pixels[o+8u]=bitcast<u32>(loss);
}
