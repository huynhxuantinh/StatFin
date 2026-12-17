// Original Hardware Monitor mark, sampled directly into a multi-resolution ICO.
// Run node tools/icon.cjs in the project root.
const fs = require("node:fs");
const clamp=t=>Math.max(0,Math.min(1,t));
function mix(a,b,t){
  t=clamp(t);
  const chan=k=>Math.round((a>>k&255)*(1-t)+(b>>k&255)*t);
  return chan(16)<<16|chan(8)<<8|chan(0);
}
function box(x,y,w,h,r){
  let a=Math.abs(x)-w+r,b=Math.abs(y)-h+r;
  return Math.hypot(Math.max(a,0),Math.max(b,0))+Math.min(Math.max(a,b),0)-r;
}
const pulse=[[-29,1],[-17,1],[-9,-21],[4,21],[14,-7],[20,1],[29,1]];
function line(x,y,[a,b],[c,d]){
  c-=a; d-=b; x-=a; y-=b;
  const t=clamp((x*c+y*d)/(c*c+d*d));
  return Math.hypot(x-t*c,y-t*d);
}
function sample(x,y,n){
  const small=n<=24;
  const t=clamp((y+.55*x+56)/110);
  const face=mix(0x192e49,0x050d21,t);
  const bezel=mix(0x96ffce,0x05b4f2,t);
  const d=box(x,y,39,39,11);
  if(d>0){
    for(const at of [-22,0,22]){
      if(box(x-at,Math.abs(y)-40,small?4.8:4,9,3)<=0 ||
         box(y-at,Math.abs(x)-40,small?4.8:4,9,3)<=0)
        return mix(0x2cbccf,0x16669e,t);
    }
    return -1;
  }
  if(d>-(small?6:4.4))return mix(bezel,0xffffff,clamp(d+1.2)*.56);
  let dist=100;
  for(let i=1;i<pulse.length;i++)
    dist=Math.min(dist,line(x,y,pulse[i-1],pulse[i]));
  if(dist<=(small?5.25:4.25))
    return mix(0x87ffaf,0x1adefa,(x+26)/55);
  return mix(face,0x00ffc8,Math.exp(-Math.max(0,dist-4)/5)*.16);
}
function plane(n){
  const data=Buffer.alloc(n*n*4),mask=Buffer.alloc(Math.ceil(n/32)*4*n);
  const grid=n<=64?8:4;
  for(let j=0;j<n;j++)for(let i=0;i<n;i++){
    let r=0,g=0,b=0,count=0;
    for(let v=0;v<grid;v++)for(let u=0;u<grid;u++){
      const rgb=sample((i+(u+.5)/grid)*100/n-50,(j+(v+.5)/grid)*100/n-50,n);
      if(rgb<0)continue;
      count++;r+=rgb>>16&255;g+=rgb>>8&255;b+=rgb&255;
    }
    const off=((n-1-j)*n+i)*4;
    if(count){
      data[off]=Math.round(b/count);data[off+1]=Math.round(g/count);
      data[off+2]=Math.round(r/count);data[off+3]=Math.round(255*count/(grid*grid));
    }else mask[(n-1-j)*Math.ceil(n/32)*4+(i>>3)]|=128>>(i%8);
  }
  const h=Buffer.alloc(40);
  [40,n,n*2,0x200001,0,data.length].forEach((x,i)=>h.writeUInt32LE(x,4*i));
  return Buffer.concat([h,data,mask]);
}
const sizes=[16,20,24,28,32,36,40,48,64,96,128,256];
const head=Buffer.alloc(6+16*sizes.length),out=[head];
head.writeUInt16LE(1,2);head.writeUInt16LE(sizes.length,4);
let pos=head.length;
sizes.forEach((n,i)=>{
  const data=plane(n),k=6+16*i;
  head[k]=head[k+1]=n%256;
  head[k+4]=1;head[k+6]=32;
  head.writeUInt32LE(data.length,k+8);head.writeUInt32LE(pos,k+12);
  pos+=data.length;out.push(data);
});
fs.writeFileSync("packaging/monitor.ico",Buffer.concat(out));
