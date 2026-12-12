// Geometry-only PLAN-011 V-02 fixture. This program never evaluates ACE or emits a PDF.
import { createInterface } from 'node:readline';
import { deflateSync, crc32 } from 'node:zlib';

function chunk(type, bytes) {
  const data = Buffer.concat([Buffer.from(type),bytes]);
  const n = Buffer.alloc(4), crc = Buffer.alloc(4);
  n.writeUInt32BE(bytes.length);
  crc.writeUInt32BE(crc32(data));
  return Buffer.concat([n,data,crc]);
}

// A numbered page makes wrong-page renders visible in the real AGE capture.
function raster(number) {
  const w=180, h=280;
  const header = Buffer.alloc(13);
  header.writeUInt32BE(w);
  header.writeUInt32BE(h,4);
  header[8]=8;
  header[9]=2;
  const row = 1+w*3;
  const bytes = Buffer.alloc(row*h,255);
  for(let y=0;y<h;y++) bytes[y*row]=0;
  function rect(x,y,W,H,color) {
    for(let i=y;i<y+H;i++) for(let j=x;j<x+W;j++) bytes.writeUIntBE(color,i*row+1+j*3,3);
  }
  const digits = ['111101101101111','010110010010111','111001111100111','111001111001111','101101111001001',
    '111100111001111','111100111101111','111001001001001','111101111101111','111101111001111'];
  rect(16,20,148,2,0x096450);
  [...String(number).padStart(2,'0')].forEach((d,i)=>{
    [...digits[Number(d)]].forEach((bit,j)=>{
      if(bit==='1') rect(16+24*i+6*(j%3),32+6*Math.floor(j/3),6,6,0x096450);
    });
  });
  for(let i=0;i<16;i++) rect(16,80+i*10,(i%4===3?84:146),2,0xd8dfe4);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',header),
    chunk('IDAT',deflateSync(bytes)),chunk('IEND',Buffer.alloc(0))]).toString('base64');
}

let revision = 0, epoch = 0;
const pages = Array.from({length:30},(_,i)=>({number:i+1,width:540,height:840}));
const empty = {headings:[],diagnostics:[],fallback:false};
for await (const line of createInterface({input:process.stdin})) {
  const {id,op,args} = JSON.parse(line);
  const reply = result => console.log(JSON.stringify({id,ok:true,result}));
  switch (op) {
    case 'open':
      epoch++; revision=1;
      reply({revision,outline:empty,engine:'geometry-only'});
      break;
    case 'edit': reply({revision:++revision}); break;
    case 'state': reply({revision,status:'success',diagnostics:[],display:{revision,pages,origins:[]}}); break;
    case 'page': {
      const n = args.number;
      const result = {png:raster(n),tag:`fixture-${epoch}-${args.revision}-${n}`};
      if ([14,16].includes(n)) setTimeout(()=>reply(result),600).unref();
      else reply(result);
      break;
    }
    case 'outline': reply(empty); break;
    case 'close': reply({released:true}); break;
    default: reply({});
  }
}
