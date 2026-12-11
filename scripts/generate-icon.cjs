const fs=require('node:fs'),z=require('node:zlib');
const n=256,pixels=Buffer.alloc((n*4+1)*n);
const sdRect=(x,y,rad,h)=>{const px=Math.abs(x)-h+rad,py=Math.abs(y)-h+rad;return Math.min(Math.max(px,py),0)+Math.hypot(Math.max(px,0),Math.max(py,0))-rad};
const segment=(x,y,a,b,c,d)=>{const u=Math.min(1,Math.max(0,((x-a)*(c-a)+(y-b)*(d-b))/((c-a)**2+(d-b)**2)));return Math.hypot(x-a-u*(c-a),y-b-u*(d-b));};
for(let y=0;y<n;y++)for(let x=0;x<n;x++){
 const k=y*(n*4+1)+1+x*4, s=sdRect(x-128,y-128,46,112);
 const mask=Math.round(255*Math.max(0,Math.min(1,0.5-s)));
 const stroke=Math.max(0,Math.min(1,7-Math.min(segment(x,y,79,65,151,65),segment(x,y,151,65,177,90),segment(x,y,177,90,177,185),segment(x,y,177,185,79,185),segment(x,y,79,185,79,65),segment(x,y,80,147,175,147),segment(x,y,104,106,149,106))));
 const colors=[88-20*y/255,76-18*y/255,158-24*y/255];
 for(let c=0;c<3;c++)pixels[k+c]=Math.round(colors[c]*(1-stroke)+242*stroke);
 pixels[k+3]=mask;
}
function chunk(type,data){
 const b=Buffer.concat([Buffer.from(type),data]);let x=0xffffffff;
 for(const v of b){x^=v;for(let j=0;j<8;j++)x=(x>>>1)^((x&1)?0xedb88320:0);}
 const head=Buffer.alloc(4),tail=Buffer.alloc(4);head.writeUInt32BE(data.length);tail.writeUInt32BE((x^0xffffffff)>>>0);
 return Buffer.concat([head,b,tail]);
}
const ih=Buffer.alloc(13);ih.writeUInt32BE(n,0);ih.writeUInt32BE(n,4);ih[8]=8;ih[9]=6;
const png=Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',ih),chunk('IDAT',z.deflateSync(pixels)),chunk('IEND',Buffer.alloc(0))]);
const ico=Buffer.alloc(22);ico.writeUInt16LE(1,2);ico.writeUInt16LE(1,4);ico.writeUInt16LE(1,10);ico.writeUInt16LE(32,12);ico.writeUInt32LE(png.length,14);ico.writeUInt32LE(22,18);
fs.writeFileSync('src-tauri/icons/icon.ico',Buffer.concat([ico,png]));
fs.writeFileSync('src-tauri/icons/icon.png',png);
