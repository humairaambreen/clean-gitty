// usage: node render.mjs <frames_dir> <audio.wav> <out.mp4> [--still V,V,V]  (stills are written next to out as still_<V>.png)
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const [frames, audio, out, flag, list] = process.argv.slice(2);
const FPS = 30, TOTAL = parseFloat(process.env.TOTAL||'134');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cg-stage-'));
let html = fs.readFileSync(path.join(here, process.env.STAGE||'stage.html'), 'utf8')
  .replace('FR/', 'file://' + frames + '/')
  .replace('../../assets/logo-dark.png', 'file://' + path.join(here, '../../assets/logo-dark.png'));
fs.writeFileSync(path.join(tmp, 'stage.html'), html);
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', ['--headless=new', '--remote-debugging-port=9333', '--window-size=1920,1080', '--hide-scrollbars', '--force-device-scale-factor=1', '--allow-file-access-from-files', '--disable-gpu-vsync', '--user-data-dir=' + path.join(tmp, 'prof'), 'file://' + path.join(tmp, 'stage.html')], { stdio: 'ignore' });
const sleep = ms => new Promise(r => setTimeout(r, ms));
let ws, id = 0; const pend = new Map();
for (let i = 0; i < 50; i++) { try { const t = await (await fetch('http://127.0.0.1:9333/json')).json(); const pg = t.find(x => x.type === 'page'); if (pg) { ws = new WebSocket(pg.webSocketDebuggerUrl); break } } catch {} await sleep(200); }
await new Promise(r => ws.addEventListener('open', r));
ws.addEventListener('message', e => { const m = JSON.parse(e.data); if (m.id && pend.has(m.id)) { pend.get(m.id)(m); pend.delete(m.id) } });
const send = (method, params = {}) => new Promise(r => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })) });
await send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
await sleep(800);
const shot = async (V, fmt) => {
  await send('Runtime.evaluate', { expression: `render(${V}); document.getElementById('foot').decode().catch(()=>{}).then(()=>1)`, awaitPromise: true });
  const r = await send('Page.captureScreenshot', fmt === 'png' ? { format: 'png' } : { format: 'jpeg', quality: 97 });
  return Buffer.from(r.result.data, 'base64');
};
if (flag === '--still') {
  for (const v of list.split(',')) fs.writeFileSync(path.join(path.dirname(out), `still_${v}.png`), await shot(parseFloat(v), 'png'));
} else {
  const ff = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(FPS), '-c:v', 'mjpeg', '-i', '-', '-i', audio, '-c:v', 'libx264', '-preset', 'medium', '-crf', '14', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '256k', '-shortest', '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'] });
  const N = TOTAL * FPS;
  for (let f = 0; f < N; f++) {
    const buf = await shot(f / FPS, 'jpeg');
    if (!ff.stdin.write(buf)) await new Promise(r => ff.stdin.once('drain', r));
    if (f % 150 === 0) console.log('frame', f, '/', N);
  }
  ff.stdin.end(); await new Promise(r => ff.on('close', r));
}
ws.close(); chrome.kill(); process.exit(0);
