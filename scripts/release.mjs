import { generateKeyPairSync, createHash, sign, createPublicKey } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync, renameSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { homedir } from 'node:os';
const [os, file, option] = process.argv.slice(2);
const secret = '.glide-signing/release.pem', pub = 'src-tauri/src/release.pub';
if (os === 'init') {
  if (existsSync(pub) || existsSync(secret)) throw Error('Signing key already configured');
  mkdirSync('.glide-signing',{recursive:true,mode:0o700});
  const pair = generateKeyPairSync('ed25519');
  writeFileSync(secret,pair.privateKey.export({format:'pem',type:'pkcs8'}),{mode:0o600,flag:'wx'});
  writeFileSync(pub,pair.publicKey.export({format:'der',type:'spki'}).subarray(-32),{flag:'wx'});
  process.exit();
}
if (!['macos','windows'].includes(os) || !file?.toLowerCase().endsWith(os==='macos'?'.zip':'.exe')) throw Error('Expected macos <Glide.zip> or windows <setup.exe>');
const key = readFileSync(secret);
if (!createPublicKey(key).export({format:'der',type:'spki'}).subarray(-32).equals(readFileSync(pub))) throw Error('Wrong release key');
const {version} = JSON.parse(readFileSync('package.json'));
const payload = readFileSync(file);
if (!payload.length || payload.length>128*1024*1024) throw Error('Invalid size');
const manifest = 'glide-v1 '+os+' '+version+' '+payload.length+' '+createHash('sha256').update(payload).digest('hex');
const header = manifest+' '+sign(null,Buffer.from(manifest),key).toString('hex')+'\n';
const out = option==='--seed' ? join(process.env.GLIDE_DATA_DIR || join(homedir(),'Library/Application Support/com.Glide.Glide'),'updates') : 'releases';
mkdirSync(out,{recursive:true});
const dest=join(out,os+'.glide');
writeFileSync(dest+'.tmp',Buffer.concat([Buffer.from(header),payload]));
renameSync(dest+'.tmp',dest);
writeFileSync(join(out,os+'.manifest'),header);
console.log(version,dest);
