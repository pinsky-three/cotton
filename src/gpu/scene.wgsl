// Linear distances in mm. The writing surface is z=0 and the wood sits at -caliper.
const IMAGE=2981888u; // 2048 x 1456
const DIRTY=IMAGE+AREA;
const WHITE=vec3f(0.994,0.983,0.954);
fn sat(x:f32)->f32{return clamp(x,0.,1.);}
fn dot2(p:vec2f)->f32{return dot(p,p);}
fn noise(p:vec2f)->f32{
    let n=vec2i(floor(p));
    let r=fract(p);let t=r*r*(3.-2.*r);
    let k=u32(n.x)+u32(n.y)*13271u;
    return mix(mix(rand(k),rand(k+1u),t.x),mix(rand(k+13271u),rand(k+13272u),t.x),t.y);
}
fn absorption(a:vec2f,b:vec4f)->vec3f{
    return a.x*vec3f(0.98,1.01,1.)+a.y*vec3f(0.78,0.49,0.125)
    +b.x*vec3f(0.009,0.225,0.42)+b.y*vec3f(0.292,0.086,0.016)
    +b.z*vec3f(0.024,0.092,0.401)+b.w*vec3f(0.033,0.70,0.385);
}
fn transmit(tau:vec3f)->vec3f {
    return pow(vec3f(0.0035)+0.9965*exp(-tau),vec3f(0.454545));
}
// Rebuild optical projections only where active transport touched the sheet.
@compute @workgroup_size(8,8)
fn flatten(@builtin(global_invocation_id) g:vec3u,@builtin(workgroup_id) tile:vec3u){
    let tileId=tile.y*150u+tile.x;
    if pixels[DIRTY+tileId]==0u && atomicLoad(&now.flags[tileId])==0u{return;}
    let id=g.y*W+g.x;
    var a=vec4f(0.);var b=vec4f(0.);
    var weight=1.;
    for(var z=0u;z<Z;z++){
        let i=id+z*AREA;
        let m=src[i];let f=fixed[i];
        a+=weight*vec4f(volume(m),f.a.x,m.a.zw+f.a.zw);
        b+=weight*(m.b+f.b);
        weight*=exp(-dz()*10.);
    }
    let tau=absorption(a.zw,b);
    let moisture=sat(0.12*a.x+0.045*a.y);
    pixels[IMAGE+id]=pack4x8unorm(vec4f(1.-transmit(tau)*(1.-0.074*moisture),moisture));
}
fn flat(xy:vec2i)->vec4f{
    let p=vec2u(clamp(xy,vec2i(0),vec2i(1199,799)));
    return unpack4x8unorm(pixels[IMAGE+p.y*W+p.x]);
}
fn paperColor(pt:vec2f)->vec4f{
    let uv=pt/PITCH-0.5;
    let c=vec2i(floor(uv));
    let k=fract(uv);
    return mix(mix(flat(c),flat(c+vec2i(1,0)),k.x),mix(flat(c+vec2i(0,1)),flat(c+vec2i(1)),k.x),k.y);
}
fn sun()->vec3f{return normalize(ctl.light.xyz);}
fn shine(n:vec3f,v:vec3f,k:f32)->f32{
    return pow(sat(dot(n,normalize(sun()+v))),k);
}
fn wood(p:vec2f,v:vec3f)->vec3f{
    let q=vec2f(p.x+0.11*p.y,p.y-0.11*p.x);
    let warp=1.15*noise(q*vec2f(0.053,0.10))+0.24*noise(q*vec2f(0.20,0.33));
    let s=vec2f(q.x,q.y+warp);
    let band=noise(s*vec2f(0.041,1.48));
    let curl=sin(18.*s.y+7.*band+0.11*s.x);
    let grain=noise(s*vec2f(0.64,12.));
    let pore=noise(s*vec2f(3.5,36.));
    let val=sat(0.20+0.29*band+0.22*grain+0.091*curl+0.12*noise(q*0.22)+0.15*(pore-0.5));
    let varnish=shine(normalize(vec3f(0.,0.25*(grain-0.5),1.)),v,9.);
    return mix(vec3f(0.118,0.060,0.037),vec3f(0.63,0.398,0.253),val)*(0.65+0.42*sun().z)+vec3f(0.048*varnish);
}
fn edge(p:vec2f)->f32{
    let d=abs(p-vec2f(18.,12.))-vec2f(18.,12.);
    let a=select(p.x,p.y,d.x>d.y);
    return max(d.x,d.y)+0.10*(noise(vec2f(a*3.,1.))-0.5)+0.088*(noise(vec2f(a*22.,2.))-0.5)+0.042*(noise(p*67.)-0.5);
}
fn tooth(p:vec2f)->f32{
    return noise(p*3.9)+0.53*noise(p*9.8)+0.32*noise(p*22.)+0.13*noise(p*52.);
}
fn paper(p:vec2f,v:vec3f)->vec3f{
    let c=paperColor(p);
    let h=tooth(p);
    let n=normalize(vec3f((h-tooth(p+vec2f(0.022,0.)))*1.55*ctl.stock.w,(h-tooth(p+vec2f(0.,0.022)))*1.55*ctl.stock.w,1.));
    let lit=0.766+0.29*sat(dot(n,sun()))+0.032*(h-0.9)+0.056*(noise(p*78.)-0.5);
    let spec=shine(n,v,50.);
    let pigment=(1.-c.rgb)*(1.+(h-1.)*0.13*c.r);
    let rim=0.96+0.04*smoothstep(0.,0.075,-edge(p));
    return WHITE*pigment*lit*rim+vec3f(c.a*(0.016+0.20*spec));
}
// Distance to an engraved numeral in the brass scale.
fn engraving(p:vec2f,digit:u32)->f32{
    let segments=array<u32,10>(63u,6u,91u,79u,102u,109u,125u,7u,127u,111u);
    let mask=segments[digit];
    var d=1.;
    for(var i=0u;i<7u;i++){
        if (mask&(1u<<i))==0u {continue;}
        if i%3u==0u {
            let h=select(select(-0.42,0.42,i==3u),0.,i==6u);
            d=min(d,length(p-vec2f(clamp(p.x,-0.21,0.21),h)));
        }else{
            let x=select(0.21,-0.21,i>=4u);
            let y=select(-0.21,0.21,i==2u || i==4u);
            d=min(d,length(p-vec2f(x,clamp(p.y,y-0.21,y+0.21))));
        }
    }
    return d;
}
fn deskScene(r:vec3f,eye:vec3f)->vec3f{
    let height=ctl.stock.x*0.001;
    let base=r.xy-eye.xy*(height/eye.z);
    let e=edge(r.xy);
    var col=paper(r.xy,eye);
    if e>0. {
        let gap=edge(base);
        let under=edge(base+height*sun().xy/sun().z);
        let shadow=(0.54+0.46*smoothstep(-0.18,0.29,under))*(1.-0.38*exp(-max(gap,0.)*4.));
        col=wood(base,eye)*shadow;
        if gap<0. {
            let ridge=0.055*sin(e*185.)+0.095*noise(base*91.);
            col=WHITE*(0.62+ridge+0.17*sat(-gap/height))*mix(vec3f(1.),1.-paperColor(clamp(r.xy,vec2f(0.),vec2f(36.,24.))).rgb,0.15);
        }
    }
    // Brushed brass straightedge. Top, bevel and cast shadow share the
    // same local basis and the graduations use the sheet's mm coordinates.
    let railDir=normalize(vec2f(-0.056,1.));
    let railN=vec2f(railDir.y,-railDir.x);
    let rail=vec2f(-1.07,11.);
    let delta=base-rail;
    let u=dot(delta,railN);
    let rise=0.80;
    let face=delta+eye.xy*(rise/eye.z);
    let w=dot(face,railN);
    let shadow=u+rise*dot(railN,sun().xy)/sun().z;
    if e>0. && w>0. {
        col*=0.65+0.35*smoothstep(-0.15,0.35,shadow);
        if u<0. {col=vec3f(0.31,0.21,0.09);}
    }
    if w<=0. {
        let y=dot(face,railDir)+11.;
        let minor=abs(fract(y+0.5)-0.5);
        let major=abs(fract(y*0.2+0.5)-0.5)*5.;
        let brushing=noise(vec2f(w*85.,y*2.));
        let highlight=dot(railN,sun().xy+eye.xy);
        let gloss=0.18*pow(sat(0.5+0.5*cos(1.15*w+0.19*y+3.*highlight)),3.);
        col=vec3f(0.74,0.554,0.31)*(0.72+0.21*sun().z+brushing*0.16)+gloss;
        if w< -5.1 {col*=0.86+0.14*smoothstep(-5.24,-5.1,w);}
        if abs(w+5.13)<0.035 {col*=0.43;}
        if abs(w+3.6)<0.65 && major<0.64 && y> -1. && y<100. {
            let value=u32(round(y*0.2))*5u;
            let label=vec2f(y-round(y*0.2)*5.,-w-3.6);
            var mark=engraving(label-vec2f(select(0.,0.30,value>=10u),0.),value%10u);
            if value>=10u {mark=min(mark,engraving(label+vec2f(0.30,0.),value/10u));}
            col=mix(vec3f(0.15,0.088,0.042),col,smoothstep(0.025,0.063,mark));
        }
        if w> -0.13 {col=vec3f(0.99,0.845,0.58)*(0.86+brushing*0.2);}
        if w< -0.25 && (w> -1.18 || (w> -2.36 && major<0.065)){
            col=mix(vec3f(0.12,0.077,0.04),col,smoothstep(0.022,0.053,minor));
        }
    }
    // A black drafting pen resting on the wood. Intersect the sight
    // ray with each conical section of the turned barrel in 3D.
    let origin=vec3f(36.96,21.4,1.35-height);
    let axis=normalize(vec3f(0.32,-1.,0.));
    let local=vec3f(base,-height)-origin;
    let axial=dot(local,axis);
    let t0=dot(eye,axis);
    let radial=local-axial*axis;
    let direction=eye-t0*axis;
    let oc=local+1.35*sun()/sun().z;
    let h=dot(oc,axis);
    let dist=length(oc-h*axis);
    if h>0. && h<45. && e>0. {
        let width=0.24+1.12*smoothstep(1.,5.,h);
        col*=1.-0.52*(1.-smoothstep(width-0.47,width+0.43,dist));
    }
    if axial> -3. && length(radial.xy)<5. {
        let ends=array<f32,7>(0.,1.45,1.77,4.8,5.2,12.7,52.);
        let radii=array<f32,7>(0.12,0.12,0.48,1.16,1.35,1.35,1.35);
        var best=0.;
        for(var k=0;k<6;k++){
            let slope=(radii[k+1]-radii[k])/(ends[k+1]-ends[k]);
            let rad=radii[k]+slope*(axial-ends[k]);
            let a=dot(direction,direction)-slope*slope*t0*t0;
            let b=dot(radial,direction)-slope*t0*rad;
            let c=dot(radial,radial)-rad*rad;
            let disc=b*b-a*c;
            if disc<=0. {continue;}
            let t=(-b+sqrt(disc))/a;
            let z=axial+t*t0;
            if t<best || z<ends[k] || z>ends[k+1] {continue;}
            best=t;
            let n=normalize(normalize(radial+direction*t)-axis*slope);
            let band=dot(n,normalize(sun()+eye));
            let line=0.68*exp(-pow(abs(band-0.923)*29.,2.));
            let ndl=sat(dot(n,sun()));
            if k<4 || abs(z-12.7)<0.17 {
                col=vec3f(0.20,0.21,0.22)+0.32*ndl+line+0.36*shine(n,eye,24.);
            }else{
                let ridges=select(0.,0.04*cos(z*41.),z<12.7);
                col=vec3f(0.032,0.041,0.058)+0.078*ndl+0.39*line+0.24*shine(n,eye,63.)+ridges;
                if abs(z-14.)<0.45 {col=vec3f(0.83,0.21,0.05)*(0.38+0.69*ndl)+line;}
            }
        }
    }
    return col;
}

fn node(p:vec3i,id:u32)->vec3f{
    let off=shapeOf(fibres[id].x);
    return (vec3f(p)+0.5+off.xyz)*vec3f(PITCH,PITCH,-dz());
}
struct Hit{ t:f32, id:u32, j:u32, along:f32, normal:vec3f, across:f32 }
// Intersect a sight ray with a tapered strand segment. The closest
// approach is measured in the plane orthogonal to the eye.
fn trace(p:vec3i,r:vec3f,eye:vec3f,cut:bool,prev:Hit)->Hit{
    if !valid(p){return prev;}
    let i=idx(vec3u(p));
    let bits=fibres[i].y;
    let b=p+vec3i(along(bits,1),0);
    if !valid(b){return prev;}
    let j=idx(vec3u(b));
    let a=node(p,i);
    let d=node(b,j)-a;
    let dp=d-eye*dot(d,eye);
    let s=clamp(dot(r-a,dp)/max(1e-9,dot(dp,dp)),0.,1.);
    let v=a+s*d-r;
    if !cut && eye.z>0. && ctl.camera.w>0. && (a+s*d).z> -ctl.camera.w {return prev;}
    let t=dot(eye,v);
    let ortho=v-eye*t;
    let rad=0.012*mix(unpack4x8snorm(fibres[i].x).w,unpack4x8snorm(fibres[j].x).w,s);
    let disc=rad*rad-dot(ortho,ortho);
    if disc<=0. {return prev;}
    let root=sqrt(disc);
    let front=t+root;
    if cut && t-root>0. {return prev;}
    let distance=select(front,min(0.,front),cut);
    if distance<=prev.t {return prev;}
    var normal=(eye*root-ortho)/rad;
    // Remove the cap's axial highlight at the interior joins of a ribbon.
    let tangent=normalize(d);
    normal=normalize(normal-0.98*tangent*dot(tangent,normal));
    if cut && front>0. {normal=eye;}
    let side=dot(normal,cross(eye,normalize(d)));
    return Hit(distance,i,j,s,normal,side);
}
fn showHit(hit:Hit,eye:vec3f,p:vec3f,section:bool)->vec3f{
    let channel=u32(ctl.vert.w);
    let f=src[hit.id];let g=src[hit.j];let a=fixed[hit.id];let b=fixed[hit.j];
    let h=hit.along;
    let movable=mix(f.a,g.a,h);
    let retained=mix(a.a,b.a,h);
    let dye=mix(f.b+a.b,g.b+b.b,h);
    let wet=movable.x+movable.y;
    let bound=retained.x;
    let attached=dot(retained.zw,vec2f(1.))+dot(mix(a.b,b.b,h),vec4f(1.));
    let tau=absorption(movable.zw+retained.zw,dye);
    let n=vec3f(hit.normal.xy,select(hit.normal.z,-hit.normal.z,eye.z<0.));
    let view=vec3f(eye.xy,abs(eye.z));
    let depth=select(abs(p.z+ctl.camera.w),abs(p.y-ctl.probe.y),section);
    let phase=f32(fibres[hit.id].y>>24u);
    let fold=hit.across+0.20*sin(phase+dot(p,vec3f(26.,19.,24.)));
    let twist=sin(dot(p,vec3f(15.,18.,11.))+phase*0.71);
    let rib=hit.across+0.09*twist;
    let striation=0.039*sin(rib*32.+phase)+0.019*sin(77.*fold)+0.05*twist*fold;
    let grain=0.074*(noise((p.xy+p.z)*1540.)-0.5);
    let lit=0.64+0.24*sat(dot(n,sun()))+0.16*sat(dot(n,view))+grain+striation-0.096/(1.+53.*fold*fold);
    let ao=0.55+0.45*exp(-depth*19.);
    if channel>0u {
        var amount=wet;
        if channel==2u{amount=bound;}
        if channel==3u{amount=attached;}
        let x=sat(log2(1.+amount*130.)/7.);
        let ramp=mix(vec3f(0.075,0.116,0.155),vec3f(0.07,0.79,0.83),sat(x*1.7));
        return mix(ramp,vec3f(1.,0.86,0.39),smoothstep(0.54,1.,x))*lit*sqrt(ao);
    }
    let gloss=sat(wet*1.6);
    let shift=select(2.15,4.8,section);
    let stain=transmit(tau*shift);
    return WHITE*stain*lit*ao*(1.-0.12*gloss)+vec3f(0.14*gloss*shine(n,view,18.));
}
fn storeHit(o:u32,hit:Hit){
    pixels[o]=hit.id;
    pixels[o+1u]=hit.j;
    pixels[o+2u]=pack2x16float(vec2f(hit.t,hit.along));
    pixels[o+3u]=pack4x8snorm(vec4f(hit.normal,hit.across));
}
fn loadHit(o:u32)->Hit{
    let t=unpack2x16float(pixels[o+2u]);
    let n=unpack4x8snorm(pixels[o+3u]);
    return Hit(t.x,pixels[o],pixels[o+1u],t.y,n.xyz,n.w);
}
fn microscope(r:vec3f,camera:vec3f,o:u32)->vec3f{
    let back=ctl.camera.w>=ctl.stock.x*0.000999;
    let eye=vec3f(camera.xy,select(camera.z,-camera.z,back));
    var hit=Hit(-100.,0u,0u,0.,vec3f(0.),0.);
    if ctl.view.z>0. {
        hit=loadHit(o);
    }else{
        let start=select(clamp(i32(ctl.camera.w/dz())-3,0,31),31,back);
        let step=select(1,-1,back);
        // Include adjacent segments at joins and the entire range of
        // possible parallax from the strand height excursion.
        let drift=(abs(eye.xy)*2.45*dz()+0.012)/(abs(eye.z)*PITCH);
        for(var z=start;z>=0 && z<32;z+=step){
            let offset=(-(f32(z)+0.5)*dz()-r.z)/eye.z;
            if hit.t>offset+(2.45*dz()+0.012)/abs(eye.z) {break;}
            let q=(r+eye*offset).xy/PITCH;
            let axis=hash(u32(z)+9u)&1u;
            let other=1u-axis;
            let lo=i32(floor(q[axis]-0.5-drift[axis]));
            let hi=i32(floor(q[axis]-0.5+drift[axis]));
            let lane=i32(floor(q[other]));
            for(var j=lo;j<=hi;j++){
                let mid=(f32(j)+1.-q[axis])*eye[other]*eye[axis]/(eye[axis]*eye[axis]+0.06);
                let center=lane+i32(round(mid));
                let span=4+i32(drift[other]*0.7);
                for(var k=center-span;k<=center+span;k++){
                    let p=select(vec3i(j,k,z),vec3i(k,j,z),axis==1u);
                    hit=trace(p,r,eye,false,hit);
                }
            }
        }
        storeHit(o,hit);
    }
    if hit.t< -90. {return vec3f(0.19,0.128,0.09);}
    return showHit(hit,eye,r+hit.t*eye,false);
}
fn crossSection(uv:vec2f,o:u32)->vec3f{
    let pt=vec3f(ctl.probe.x+(uv.x-0.5)*ctl.probe.z,ctl.probe.y,-uv.y*ctl.stock.x*0.001);
    let base=vec3i(floor(pt/vec3f(PITCH,PITCH,-dz())));
    let eye=vec3f(0.,1.,0.);
    var hit=Hit(-100.,0u,0u,0.,vec3f(0.),0.);
    if ctl.view.w>0. {hit=loadHit(o);}else{
    for(var j=0;j>= -3;j--){
        for(var z=-3;z<=3;z++){
            let axis=hash(u32(base.z+z)+9u)&1u;
            let span=select(2,4,axis==1u);
            for(var x=-span;x<=span;x++){
                hit=trace(base+vec3i(x,j,z),pt,eye,true,hit);
            }
        }
        if hit.t> -0.008+f32(j)*PITCH {break;}
    }
    storeHit(o,hit);
    }
    if hit.t< -90. {return vec3f(0.32,0.289,0.25);}
    return showHit(hit,eye,pt+hit.t*eye,true);
}
@compute @workgroup_size(8,8)
fn scene(@builtin(global_invocation_id) gid:vec3u){
    let size=vec2f(ctl.frame.yz);
    let pix=vec2f(gid.xy)+0.5;
    let o=DIRTY+TILES+(gid.y*ctl.frame.y+gid.x)*4u;
    var col=vec3f(0.);
    if gid.y>=ctl.frame.z {
        col=crossSection(vec2f(pix.x/size.x,(pix.y-size.y)/f32(ctl.frame.w)),o);
    }else{
        let uv=(pix/size-0.5)*vec2f(ctl.view.x,1.)*(ctl.camera.z/min(1.5,ctl.view.x));
        let x=ctl.horiz.xyz;let y=ctl.vert.xyz;
        let eye=cross(x,y);
        let p=vec3f(ctl.camera.xy,-ctl.camera.w)+x*uv.x+y*uv.y;
        let r=p-eye*((p.z+ctl.camera.w)/eye.z);
        if ctl.horiz.w==0. {
            col=deskScene(r,eye);
            // Soft daylight across the desk from a divided window.
            let sky=normalize(ctl.light.xy);
            let pane=dot(r.xy-vec2f(18.,12.),vec2f(sky.y,-sky.x));
            let shade=(1.-smoothstep(8.,16.,pane))+0.70*smoothstep(16.,22.,pane);
            let sill=smoothstep(-21.,-10.,dot(r.xy-vec2f(18.,12.),sky));
            col*=mix(vec3f(0.64,0.71,0.83),vec3f(1.),mix(1.,shade*sill,ctl.view.y));
        }
        else {col=microscope(r,eye,o);}
    }
    let warmth=ctl.light.w;
    col*=vec3f(1.+0.05*warmth,1.,1.-0.105*warmth)*ctl.probe.w;
    pixels[gid.y*ctl.frame.y+gid.x]=pack4x8unorm(vec4f(col,1.));
}
