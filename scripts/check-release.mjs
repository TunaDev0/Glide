// Verify the exact bytes that will be shipped, independently of the signing step.
import {createHash,createPublicKey,verify} from 'node:crypto'
import {readFileSync as read} from 'node:fs'
import assert from 'node:assert/strict'
const {version}=JSON.parse(read('package.json'))
const dir='releases/'+version
const publicKey=createPublicKey({
  key:Buffer.concat([Buffer.from('302a300506032b6570032100','hex'),read('src-tauri/src/release.pub')]),
  format:'der',type:'spki'
})
for(const platform of process.argv.slice(2)){
  assert(['macos','windows'].includes(platform))
  const manifest=read(dir+'/'+platform+'.manifest','utf8').trimEnd()
  const file=read(dir+'/'+platform+'.glide')
  const header=Buffer.from(manifest+'\n')
  assert(file.subarray(0,header.length).equals(header),'Package header mismatch')
  const bytes=file.subarray(header.length)
  const hash=createHash('sha256').update(bytes).digest('hex')
  const body=['glide-v1',platform,version,bytes.length,hash].join(' ')
  assert(manifest.startsWith(body+' '),'Wrong platform, version, size or digest')
  const signature=manifest.slice(body.length+1)
  assert(/^[a-f0-9]{128}$/.test(signature))
  assert(verify(null,Buffer.from(body),publicKey,Buffer.from(signature,'hex')),'Invalid update signature')
  const payload=platform==='windows'?'Glide-Setup.exe':'Glide-update.zip'
  assert(bytes.equals(read(dir+'/'+payload)),'Update differs from '+payload)
  console.log('Verified',platform,version,hash)
}
