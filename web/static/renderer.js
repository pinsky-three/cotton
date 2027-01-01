// WASM owns the drawing. With WebGPU we dispatch the same WGSL and tile
// layout as desktop Print::draw. Only one readback can be in flight.
export async function printer() {
  const adapter = await navigator.gpu?.requestAdapter()
  if (!adapter) return null
  const device = await adapter.requestDevice()
  const source = await Promise.all(['cotton.wgsl','print.wgsl'].map(async name => {
    const response = await fetch(name)
    if (!response.ok) throw Error(name)
    return response.text()
  }))
  const module = device.createShaderModule({code:source.join('\n')})
  const pipeline = await device.createComputePipelineAsync({
    layout:'auto', compute:{module,entryPoint:'print_sheet'}
  })
  const U = GPUBufferUsage
  const buffers = []
  let reader, group, lost = false
  device.lost.then(() => { lost = true })
  function allocate(binding,size,usage) {
    buffers[binding]?.destroy()
    buffers[binding] = device.createBuffer({size,usage})
    group = null
  }
  allocate(0,48,U.UNIFORM | U.COPY_DST)
  return {
    sync(api) {
      for (const id of [1,2,3,5]) {
        const bytes = api.bytes(id)
        if (bytes > device.limits.maxStorageBufferBindingSize) throw Error('Oversized proof')
        if (!buffers[id] || buffers[id].size < bytes) allocate(id,bytes,U.STORAGE | U.COPY_DST)
        device.queue.writeBuffer(buffers[id],0,api.memory.buffer,api.pointer(id),bytes)
      }
    },
    async draw(w,h,[extent,mm,dpi,pitch],progress,ivory) {
      if (lost) throw Error('WebGPU unavailable')
      const size = w*h*4
      if (!reader || reader.size < size) {
        reader?.destroy()
        reader = device.createBuffer({size,usage:U.COPY_DST | U.MAP_READ})
        allocate(4,size,U.STORAGE | U.COPY_SRC)
      }
      group ??= device.createBindGroup({layout:pipeline.getBindGroupLayout(0),
        entries:buffers.map((buffer,binding)=>({binding,resource:{buffer}}))})
      device.queue.writeBuffer(buffers[0],0,new Float32Array([
        w,h,2656/w,mm,0,0,extent/h,extent,dpi,progress,pitch,Number(ivory)
      ]))
      const encoder = device.createCommandEncoder()
      const pass = encoder.beginComputePass()
      pass.setPipeline(pipeline)
      pass.setBindGroup(0,group)
      pass.dispatchWorkgroups(Math.ceil(w/8),Math.ceil(h/8))
      pass.end()
      encoder.copyBufferToBuffer(buffers[4],0,reader,0,size)
      device.queue.submit([encoder.finish()])
      await reader.mapAsync(GPUMapMode.READ,0,size)
      const pixels = new Uint8ClampedArray(reader.getMappedRange(0,size)).slice()
      reader.unmap()
      return new ImageData(pixels,w,h)
    }
  }
}

// Canvas fallback on browsers without compute shaders. Keep the same paths
// and mark times. Approximate the paper grain and the front of a marker wash.
let texture
function grain(ctx) {
  if (!texture) {
    texture = document.createElement('canvas')
    texture.width = texture.height = 384
    const t = texture.getContext('2d'), im = t.createImageData(384,384)
    let seed = 137
    const noise = () => ((seed = Math.imul(seed,1664525)+1013904223>>>0) / 4294967296)-.5
    const field = Float32Array.from({length:384*384},noise)
    for (let i=0;i<field.length;i++) {
      const n = 24*field[i]+15*field[(i+385)%field.length]+14*field[(i+384)%field.length]
      im.data.fill(n>0?255:0,i*4,i*4+3)
      im.data[i*4+3] = Math.abs(n)*1.35
    }
    t.putImageData(im,0,0)
  }
  ctx.fillStyle = ctx.createPattern(texture,'repeat')
  ctx.fillRect(0,0,ctx.canvas.width,ctx.canvas.height)
}
export function plot(ctx,paths,height,t,ivory,bands) {
  ctx.save()
  ctx.scale(ctx.canvas.width/2656,ctx.canvas.height/height)
  ctx.fillStyle = ivory?'#0a0b17':bands?'#f3ece5':'#f7f3ed'
  ctx.fillRect(0,0,2656,height)
  ctx.lineCap = ctx.lineJoin = 'round'
  if (bands) {
    ctx.beginPath()
    ctx.rect(302,301,2032,3154)
    ctx.clip()
  }
  for (let i=0;i<paths.length;) {
    const ink = paths[i], width = paths[i+1], start = paths[i+3], end = paths[i+4], n = paths[i+5]
    if (t<=start) break
    i += 6
    const f = Math.min(1,(t-start)/(end-start))
    ctx.strokeStyle = ctx.fillStyle = ivory
      ? 'rgba(244,240,230,'+(1-(ink>>16)/255)+')'
      : '#'+ink.toString(16).padStart(6,'0')
    ctx.lineWidth = width
    ctx.beginPath()
    let low=height, high=0
    const count=width?Math.ceil(n*f):n
    for (let j=0;j<count;j++) {
      const y=paths[i+2*j+1]
      low=Math.min(low,y)
      high=Math.max(high,y)
      ctx.lineTo(paths[i+2*j],y)
    }
    if (width) ctx.stroke()
    else if (f===1) ctx.fill('evenodd')
    else {
      ctx.save()
      ctx.clip('evenodd')
      ctx.fillRect(0,low,2656,(high-low)*f)
      ctx.restore()
    }
    i+=2*n
  }
  ctx.restore()
  grain(ctx)
}
