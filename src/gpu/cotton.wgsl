// Shared surface statistics for the live sheet and large dry prints.
fn hash(n:u32)->u32 {
    var h=n*0x9e3779b9u;
    h=(h^(h>>16u))*0x7feb352du;
    h=(h^(h>>15u))*0x846ca68bu;
    return h^(h>>16u);
}
fn rand(n:u32)->f32 {return f32(hash(n)>>8u)*(1./16777216.);}
fn noise(p:vec2f)->f32{
    let n=vec2i(floor(p));
    let r=fract(p);let t=r*r*(3.-2.*r);
    let k=u32(n.x)+u32(n.y)*13271u;
    return mix(mix(rand(k),rand(k+1u),t.x),mix(rand(k+13271u),rand(k+13272u),t.x),t.y);
}
fn tooth(p:vec2f)->f32{
    return noise(p*3.9)+0.53*noise(p*9.8)+0.32*noise(p*22.)+0.13*noise(p*52.);
}
// The scanned stock has longer correlations along the sheet than
// across it. Frequencies and all offsets are in physical sheet space.
fn grain(p:vec2f)->f32{
    let q=vec2f(p.x-0.29*p.y,p.y+0.29*p.x);
    let ridge=noise(q*vec2f(6.7,3.));
    let strands=noise(q*vec2f(23.,9.)+ridge*0.7);
    let flecks=noise(p*32.);
    return 0.70*ridge+0.47*strands+0.29*flecks-0.73;
}
// A tapered strand in each staggered strip. Width and length are in mm.
// A raised fibre has a lit side and a recessed side under oblique light.
fn lint(p:vec2f,axis:vec2f,span:f32,seed:u32)->f32{
    let side=vec2f(axis.y,-axis.x);
    let lane=dot(p,side)*6.6;
    let along=dot(p,axis)/span;
    let k=seed+u32(i32(floor(lane)))*3569u;
    let v=along+rand(k);
    let r=unpack4x8unorm(hash(k+u32(i32(floor(v)))*19u+1u))-0.5;
    let t=fract(v)-0.5;
    let d=(fract(lane)-0.5-0.36*r.x-0.65*r.y*t+0.35*r.z*t*t)/(0.155+0.085*r.w);
    let slope=clamp(dot(side,sun().xy)*1.7,-1.,1.);
    return (1.-smoothstep(0.14,0.50,abs(t)))*(0.9+0.65*r.z)
        *(exp(-d*d)-0.70*exp(-0.52*(d+1.65*slope)*(d+1.65*slope)));
}
