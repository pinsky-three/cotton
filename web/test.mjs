import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'
const binary = await readFile(new URL('./target/wasm32-unknown-unknown/release/cotton_web.wasm', import.meta.url))
const {instance:{exports: api}} = await WebAssembly.instantiate(binary)
for (let n=0; n<8; n++) {
  const params = new Float32Array(api.memory.buffer, api.preset(Math.max(0,n-2)), 9)
  api.prepare(n,15,params[8], ...params.slice(0,8),true)
  assert.equal(api.bytes(1),83*119*8)
  for (const binding of [2,3,5,6]) assert.ok(api.bytes(binding)>0)
  const paths = new Float32Array(api.memory.buffer,api.pointer(6),api.bytes(6)/4)
  assert.ok(paths.every(Number.isFinite))
  let offset=0, count=0
  while(offset<paths.length) {
    assert.ok(paths[offset+5]>=2)
    offset+=6+paths[offset+5]*2
    count++
  }
  assert.equal(offset,paths.length)
  if (n<2) assert.equal(count,[147,247][n])
  console.log(n, count,'paths')
}
const frame=(ticks,mode,full)=>{
  const p=api.wet_frame(ticks,mode,full,0.65,0.5,0.75)
  return new Uint8Array(api.memory.buffer,p,960*640*4).slice()
}
const clean=frame(0,0,true)
api.stroke(1,0.5,1,0.25,0.5,0.75,0.5,0.15)
const wet=frame(1,0,false)
assert.ok(api.drying())
assert.ok(wet.some((v,i)=>v!==clean[i]))
assert.deepEqual(wet,frame(0,0,true))
assert.ok(frame(4,2,true).some((v,i)=>v!==wet[i]))
api.clear_sheet()
assert.deepEqual(frame(0,0,true),clean)
console.log('Wet paper, ink, transport, partial rendering and reset passed')
