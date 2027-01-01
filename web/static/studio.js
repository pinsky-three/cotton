import {printer, plot} from './renderer.js'
const $ = id=>document.getElementById(id)
const canvas = document.querySelector('canvas')
const ctx = canvas.getContext('2d',{alpha:false})
const titles = ['Bands','Contours','Contracorriente','Vórtice','Marea','Órbita','Falla','Roseta','Tinta libre']
const families = titles.slice(2,8)
const layers = [
  ['Campo','Malla','Bordes','Arcos'],['Campo','Espiral','Costillas','Ojos'],
  ['Campo','Ondas','Costillas','Bucles'],['Campo','Discos','Marcas','Centros'],
  ['Campo','Orillas','Costillas','Islas'],['Campo','Pétalos','Venas','Semillas']
]
const bounds = [
  ['Real',-1,1],['Imaginaria',-1,1],['Torsión',-1.571,1.571],['Interior',0,.95],
  ['Exterior',0,.065,.0001],['Ángulo',0,6.283],['Rotación',0,6.283],['Escala',.65,2.8]
]
let api, gpu, page=2, family=0, values, mask, underlay, ivory=false
let tool=1, mode=0, diameter=.48, flow=1, stock=[.65,.5,.75], full=true
let zoom=1, pos=[0,0], pointer=null, progress=1, playing=false, last=0
let geometry=true, info, paths, waiting=false, busy=false, dirty=false, version=0
const wet=()=>page===8
const mapping=()=>page>=2 && !wet()
const resize=()=>{
  const view=$('viewport')
  const ratio=wet()?1.5:2656/(info?.[0]||2656)
  const padding=window.innerWidth>740?48:24
  const h=Math.max(10,Math.min((view.clientWidth-padding)/ratio,view.clientHeight-padding))*zoom
  const w=h*ratio
  for (const [i,limit] of [w,h].entries()) pos[i]=Math.max(-limit*.45,Math.min(limit*.45,pos[i]))
  Object.assign(canvas.style,{width:w+'px',height:h+'px',transform:'translate('+pos[0]+'px,'+pos[1]+'px)'})
  $('fit').textContent=Math.round(zoom*100)+' %'
}
function changeZoom(scale) {
  zoom=Math.max(1,Math.min(5,scale))
  if(zoom===1) pos=[0,0]
  resize()
  request()
}
function range(input) {
  input.style.setProperty('--value',(input.value-input.min)/(input.max-input.min)*100+'%')
}
function setTime(t) {
  progress=t
  $('progress').value=t*1000
  $('percent').textContent=Math.round(t*100)+' %'
  range($('progress'))
}
function play(on) {
  playing=on
  if (on && progress===1) setTime(0)
  last=performance.now()
  $('play').innerHTML=on?'<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 4h3v16H6zM15 4h3v16h-3z"/></svg>':'<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 4 20 12 6 20Z"/></svg>'
  $('play').title=$('play').ariaLabel=on?'Pausar':'Reproducir'
  request()
}
function request(rebuild=false) {
  if (rebuild) geometry=true
  dirty=true
  if (!busy && !waiting && api) {
    waiting=true
    requestAnimationFrame(render)
  }
}
function size(w,h) {
  if(canvas.width!==w || canvas.height!==h) {
    canvas.width=w
    canvas.height=h
  }
}
function showWet() {
  const offset=api.wet_frame(3,mode,full,...stock)
  full=false
  size(960,640)
  ctx.putImageData(new ImageData(new Uint8ClampedArray(api.memory.buffer,offset,960*640*4),960,640),0,0)
  if(api.drying()) request()
}
function loadPaths() {
  api.prepare(page,mask,underlay,...values,!!gpu)
  const copy=id=>new Float32Array(api.memory.buffer,api.pointer(id),api.bytes(id)/4).slice()
  info=copy(0)
  paths=copy(6)
  geometry=false
  if (gpu) gpu.sync(api)
  resize()
}
async function render(now) {
  waiting=false
  busy=true
  dirty=false
  const frame=version
  try {
    if (wet()) showWet()
    else {
      if (playing) {
        setTime(Math.min(1,progress+Math.max(0,Math.min(150,now-last))/30000))
        last=now
        if (progress===1) play(false)
      }
      if (geometry) loadPaths()
      const h=playing?900:Math.min(2656,Math.round(1650*zoom))
      const w=Math.round(2656*h/info[0])
      if (gpu) {
        const image=await gpu.draw(w,h,info,progress,ivory)
        if (frame!==version) return
        size(w,h)
        ctx.putImageData(image,0,0)
      } else {
        size(w,h)
        plot(ctx,paths,info[0],progress,ivory,page===0)
      }
      if (playing) request()
    }
    $('engine').textContent=wet()?'Rust · WASM':gpu?'Rust · WebGPU':'Rust · Canvas 2D'
    canvas.hidden=false
    $('status').hidden=true
    $('save').disabled=false
    $('play').disabled=false
  } catch(e) {
    if (!wet() && gpu) {
      console.warn('Canvas 2D',e)
      gpu=null
      request(true)
    } else fail(e)
  } finally {
    busy=false
    if(dirty) request()
  }
}
function fail(e) {
  console.error(e)
  playing=false
  $('status').textContent='No se pudo preparar el papel. Recarga la página para volver a intentarlo.'
  $('status').hidden=false
}
function preset(n) {
  family=n
  const p=api.preset(n)
  const data=new Float32Array(api.memory.buffer,p,9)
  values=Array.from(data.slice(0,8))
  underlay=data[8]
  mask=15
}
function section(name) {
  const node=document.createElement('section')
  if(name) node.innerHTML='<h3>'+name+'</h3>'
  $('controls').append(node)
  return node
}
function select(parent,name,options,index,change,id='') {
  const node=document.createElement('select')
  node.ariaLabel=name
  node.id=id
  for (const option of options) node.add(new Option(option))
  node.selectedIndex=index
  node.onchange=()=>change(node.selectedIndex)
  if(id==='family') parent.append(node)
  else {
    const label=document.createElement('label')
    label.append(name,node)
    parent.append(label)
  }
  return node
}
function ruler(parent,[label,min,max,step=.001],value,change) {
  const row=document.createElement('label')
  row.className='param'
  row.innerHTML=label+'<input type="range"><output></output>'
  const input=row.querySelector('input')
  Object.assign(input,{min,max,step,value})
  function read() {
    range(input)
    row.lastChild.textContent=Number(input.value).toFixed(-Math.log10(step)).replace('.',',')
  }
  input.oninput=()=>{
    read()
    change(Number(input.value))
  }
  read()
  parent.append(row)
}
function chartControls() {
  const top=section()
  select(top,'Transformación',families,family,n=>{preset(n);choose(n+2)},'family')
  const pair=document.createElement('div')
  pair.className='pair'
  pair.innerHTML='<button id="vary">Variación</button><button class="quiet" id="reset">Restablecer</button>'
  top.append(pair)
  $('reset').onclick=()=>{preset(family);ivory=false;choose(family+2)}
  $('vary').onclick=()=>{
    values=values.map((v,i)=>{
      const [,lo,hi]=bounds[i]
      return Math.max(lo,Math.min(hi,v+(Math.random()-.5)*(hi-lo)*.34))
    })
    tools()
    request(true)
  }
  const pars=section('Transformación')
  bounds.forEach((spec,i)=>ruler(pars,spec,values[i],v=>{values[i]=v;request(true)}))
  const area=section('Capas')
  const list=document.createElement('div')
  list.className='layers'
  area.append(list)
  layers[family].forEach((name,i)=>{
    const label=document.createElement('label')
    const box=document.createElement('input')
    box.type='checkbox'
    box.checked=!!(mask & (1<<i))
    box.onchange=()=>{
      const next=mask^(1<<i)
      if(!next) {box.checked=true;return}
      mask=next
      request(true)
    }
    label.append(box,name)
    list.append(label)
  })
  select(area,'Fondo',['Ninguno',...families],underlay+1,i=>{underlay=i-1;request(true)})
  select(area,'Tinta',['Carbón sobre papel','Marfil sobre negro'],+ivory,i=>{ivory=!!i;request()})
}
function inkControls() {
  const tools=section('Tinta libre')
  select(tools,'Pluma',['Técnica · carbón','Fuente · índigo','Marcador · bermellón'],tool,i=>{
    tool=i
    diameter=[.30,.48,1.8][i]
    flow=1
    $('controls').replaceChildren()
    inkControls()
  })
  ruler(tools,['Punta (mm)',.1,2.5,.01],diameter,v=>diameter=v)
  ruler(tools,['Caudal ×',.2,2,.01],flow,v=>flow=v)
  const paper=section('Algodón · 300 g/m²')
  ;['Encolado','Humedad','Relieve'].forEach((name,i)=>ruler(paper,[name,0,1,.01],stock[i],v=>{
    stock[i]=v
    full=true
    request()
  }))
  select(paper,'Vista',['Papel','Película','Poros','Fibras','Núcleo','Pigmento fijo'],mode,i=>{mode=i;full=true;request()})
  const sample=section()
  sample.innerHTML='<div class="pair"><button id="sample">Probar tinta</button><button id="clear" class="quiet">Limpiar</button></div><p>Traza una línea y cambia de vista para observar cómo el líquido penetra en el papel.</p>'
  $('sample').onclick=()=>{
    for(let i=0;i<90;i++) {
      const p=t=>[.12+t*.76,.5+.19*Math.sin(t*3.8*Math.PI)]
      api.stroke(tool,diameter,flow,...p(i/90),...p((i+1)/90),.009)
    }
    request()
  }
  $('clear').onclick=()=>{api.clear_sheet();full=true;request()}
}
function tools() {
  $('controls').replaceChildren()
  if (wet()) inkControls()
  else if (mapping()) chartControls()
  else {
    const top=section()
    top.innerHTML='<h2>'+titles[page]+'</h2><p>'+(page===0?
      'Las pasadas de marcador forman las bandas de color. El trazo de carbón define las aristas.':
      'Líneas de distintos grosores recorren una retícula curva. La tinta de color destaca los volúmenes.')+'</p>'
    const data=section('Proceso de dibujo')
    data.innerHTML='<p>'+(page===0?'147 trazos · 2400 ppp':'247 trazos · 1200 ppp')+' en el original digital.</p><p>Reproduce la secuencia o arrastra la barra para seguir cada trazo.</p><button id="replay">Desde el inicio</button>'
    $('replay').onclick=()=>{setTime(0);play(true)}
  }
}
function choose(n) {
  page=n
  version++
  pointer=null
  full=true
  if (!mapping()) ivory=false
  canvas.classList.toggle('wet',wet())
  canvas.ariaLabel=titles[n]
  $('transport').hidden=wet()
  $('wetInfo').hidden=!wet()
  $('save').disabled=true
  document.querySelectorAll('[data-page]').forEach(b=>b.ariaPressed=String(+b.dataset.page===(mapping()?2:n)))
  setTime(1)
  play(false)
  tools()
  document.querySelector('aside').scrollTop=0
  changeZoom(1)
  request(true)
}
function expand() {
  const on=document.body.classList.toggle('expanded')
  $('expand').title=$('expand').ariaLabel=on?'Salir de vista ampliada':'Ampliar vista'
}
function locationOnSheet(e) {
  const box=canvas.getBoundingClientRect()
  return [(e.clientX-box.left)/box.width,(e.clientY-box.top)/box.height]
}
function trace(e) {
  const next=locationOnSheet(e)
  if (wet()) {
    api.stroke(tool,diameter,flow,...pointer.point,...next,Math.max(.002,Math.min(.06,(e.timeStamp-pointer.time)/1000)))
    request()
  } else {
    pos[0]+=e.clientX-pointer.x
    pos[1]+=e.clientY-pointer.y
    resize()
  }
  pointer={id:e.pointerId,x:e.clientX,y:e.clientY,point:next,time:e.timeStamp}
}
function bind() {
  for (const b of document.querySelectorAll('[data-page]')) b.onclick=()=>choose(+b.dataset.page===2?2+family:+b.dataset.page)
  $('zoomIn').onclick=()=>changeZoom(zoom*1.25)
  $('zoomOut').onclick=()=>changeZoom(zoom/1.25)
  $('fit').onclick=()=>changeZoom(1)
  $('play').onclick=()=>play(!playing)
  $('expand').onclick=expand
  $('progress').oninput=e=>{play(false);setTime(+e.target.value/1000)}
  $('save').onclick=()=>{
    const link=document.createElement('a')
    link.download='Cotton-'+titles[page]+'.png'
    canvas.toBlob(blob=>{
      if(!blob) return
      link.href=URL.createObjectURL(blob)
      link.click()
      setTimeout(()=>URL.revokeObjectURL(link.href),30000)
    })
  }
  canvas.onpointerdown=e=>{
    if(pointer || e.button!==0) return
    canvas.setPointerCapture(e.pointerId)
    pointer={x:e.clientX,y:e.clientY,point:locationOnSheet(e),time:e.timeStamp-10}
    trace(e)
  }
  canvas.onpointermove=e=>{if(pointer?.id===e.pointerId) trace(e)}
  canvas.onlostpointercapture=()=>{pointer=null}
  canvas.onwheel=e=>{
    if(wet()) return
    e.preventDefault()
    changeZoom(zoom*Math.exp(-e.deltaY*.002))
  }
  window.onkeydown=e=>{
    if(e.key==='Escape' && document.body.classList.contains('expanded')) expand()
    if(e.code==='Space' && !wet() && [canvas,document.body].includes(e.target)) {
      e.preventDefault()
      play(!playing)
    }
  }
  new ResizeObserver(resize).observe($('viewport'))
}
try {
  const response=await fetch('cotton.wasm')
  const {instance}=await WebAssembly.instantiateStreaming(response)
  api=instance.exports
  preset(0)
  bind()
  choose(2)
  gpu=await printer().catch(()=>null)
  if(gpu) request(true)
} catch(e) {fail(e)}
