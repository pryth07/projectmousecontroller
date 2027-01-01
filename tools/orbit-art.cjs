// Run with Node 24 from the repository root to regenerate the welcome gesture and icons.
const fs=require('node:fs')
const {deflateSync,crc32}=require('node:zlib')
let size,scale,buf,depth,ringAmount
function setup(n){
 size=n;scale=size/3.35
 buf=new Float32Array(size*size*4)
 depth=new Float32Array(size*size)
}
const {sin,cos,sqrt,PI,pow,max,min,exp,hypot}=Math
const rad=a=>a*PI/180, clamp=a=>max(0,min(1,a))
const mix=(a,b,t)=>a.map((x,i)=>x+(b[i]-x)*t)
const rx=([x,y,z],a)=>[x,y*cos(a)-z*sin(a),y*sin(a)+z*cos(a)]
const rz=([x,y,z],a)=>[x*cos(a)-y*sin(a),x*sin(a)+y*cos(a),z]
const norm=v=>v.map(x=>x/hypot(...v))

function shade(x,y,z,X,Y,Z,h,part,r){
 let l=1/sqrt(X*X+Y*Y+Z*Z);X*=l;Y*=l;Z*=l
 if(part==='Orbit'){
 let t=clamp((x+1.53)/3.06)
 let rgb=t<.34?mix([255,28,255],[252,54,153],t/.34):t<.68?mix([252,54,153],[255,105,117],(t-.34)/.34):mix([255,105,117],[255,202,106],(t-.68)/.32)
 return rgb
 }
 let key=pow(max(0,-.64*X+.56*Y+.52*Z),5)
 let fill=pow(max(0,.83*X+.4*Y+.38*Z),7)
 let edge=pow(clamp(1-Z),3.3)
 let glint=pow(max(0,-.83*X+.46*Y+.31*Z),22)
 let top=pow(max(0,.08*X+.95*Y+.30*Z),14)
 let bounce=pow(max(0,.35*X-.84*Y+.41*Z),9)
 let contact=1-.54*exp(-(((h-1.14)/.15)**2))
 let grain=0
 let b=9+grain+6*max(Y,0)+contact*(47*key+29*fill+29*glint+18*top+12*bounce)
 let rim=clamp(edge*2.05)*(.92+.08*Y)

 let lip= h>1.5 ? .62*exp(-(((r-.61)/.0045)**2)):0
 rim=clamp(rim+lip)
 return [b+211*rim,b*.90+119*rim,b*1.24+246*rim]
}
function tri(a,b,c,part){
 const x0=max(0,Math.floor(min(a[0],b[0],c[0]))),x1=min(size-1,Math.ceil(max(a[0],b[0],c[0])))
 const y0=max(0,Math.floor(min(a[1],b[1],c[1]))),y1=min(size-1,Math.ceil(max(a[1],b[1],c[1])))
 let dx=b[0]-a[0],dy=b[1]-a[1],ex=c[0]-a[0],ey=c[1]-a[1],det=dx*ey-dy*ex
 if(det<1e-9)return
 for(let j=y0;j<=y1;j++)for(let i=x0;i<=x1;i++){
 let u=((i-a[0])*ey-(j-a[1])*ex)/det,v=((j-a[1])*dx-(i-a[0])*dy)/det
 if(u<0||v<0||u+v>1)continue
 let p=i+j*size,k=p*4,w=1-u-v,z=a[2]*w+b[2]*u+c[2]*v
 if(z<=depth[p]+1e-7)continue
 depth[p]=z
 let val=n=>a[n]*w+b[n]*u+c[n]*v
 let rgb=shade((i-size/2)/scale,(size/2-j)/scale,z,val(3),val(4),val(5),val(6),part,val(7))
 const alpha=part==='Orbit'?.89*ringAmount:1
 for(let n=0;n<3;n++)buf[k+n]=rgb[n]*alpha+buf[k+n]*(1-alpha)
 buf[k+3]=alpha+buf[k+3]*(1-alpha)
 }
}


const smooth=x=>clamp(x)**2*(3-2*clamp(x))
// Continuous velocity through the approach, turn and return.
// Right-stick trace sampled at 50 ms. Round the transition onto and off the rim.
const heading=[-49,-45,-39,-34,-29,-22,-13,-3,9,20,35,55,77,96,111,130,150,169,191,214,241,263,284,300,310,324,330,334,339,343,347,351,352,353,353]
const pressure=[0,.32,.76,.966,1]
function spline(values,p){
 const k=Math.floor(p),u=p-k,v=1-u
 const get=i=>values[max(0,min(values.length-1,k+i))]
 return (v*v*v*get(-1)+(4-6*u*u+3*u*u*u)*get(0)+(4-6*v*v+3*v*v*v)*get(1)+u*u*u*get(2))/6
}
function stroke(t){
 const p=(t-.10)*20
 const angle=rad(spline(heading,p))
 const reach=spline(pressure,p)*spline([1,.995,.87,.43,.13,0],p-29)
 return {angle,reach}
}

function draw(t,ringMode=1,limit=15){
 const {angle,reach}=stroke(t)
 const dx=sin(angle),dz=-cos(angle)
 const sa=sin(rad(limit)*reach),ca=cos(rad(limit)*reach)
 const travel=.265*reach
 ringAmount=ringMode===1?smooth((t-1.58)/.48):ringMode===2?1:0

const center=[-.248,-.68,0], tilt=rad(-22), pitch=rad(6)
function render(part,rows,position,N=96){
 let prev=null
 for(const row of rows){
   const current=[]
   for(const [p,n,h,r] of row){
     const [x,y,z]=rx(position(p),rad(19))
     const nn=rx(part==='Orbit'?rz(n,rad(-8)):rz(rx(n,pitch),tilt),rad(19))
     current.push([size/2+x*scale,size/2-y*scale,z,...nn,h,r,0,0])
   }
   if(prev)for(let j=0;j<N;j++){
     let k=(j+1)%N
     tri(prev[j],prev[k],current[j],part);tri(prev[k],current[k],current[j],part)
   }
   prev=current
 }
}
const place=v=>rz(rx(v,pitch),tilt).map((x,i)=>x+center[i])
const N=96, height=.54, origin=-.063, edge=.94
const dome=(x,z)=>origin+height*sqrt(max(0,1-x*x-z*z))
const dn=([x,y,z])=>norm([x,(y-origin)/(height*height),z])
const sub=(a,b)=>a.map((v,i)=>v-b[i])
const cross=([a,b,c],[x,y,z])=>norm([b*z-c*y,c*x-a*z,a*y-b*x])
let base=[],body=[]
const put=(rows,k,p,n,h,r)=>{(rows[k]??=[]).push([p,n,h,r])}
const cap=[[.329,1.06],[.342,1.133],[.38,1.186],[.46,1.216],[.61,1.245],[.754,1.29],[.844,1.353],[.892,1.412],[.902,1.486],[.894,1.556],[.868,1.607],[.816,1.641],[.749,1.65],[.691,1.64],[.652,1.62],[.62,1.585],[.607,1.55],[.585,1.538],[.55,1.525],[.485,1.507],[.38,1.489],[.25,1.475],[.12,1.468],[.0001,1.465]]
for(let j=0;j<N;j++){
 const theta=2*PI*j/N,c=cos(theta),s=sin(theta)
 let k=0
 const flat=[0,-1,0]
 put(base,k++,[0,-.12,0],flat,-.12,0)
 put(base,k++,[.95*c,-.12,.95*s],flat,-.12,.95)
 for(let i=1;i<=5;i++){
   const a=PI/2*(i/5-1),r=.95+.05*cos(a),h=-.12+(origin+.12)*(1+sin(a))
   put(base,k++,[r*c,h,r*s],[c*cos(a),sin(a),s*cos(a)],h,r)
 }
 for(let i=1;i<=6;i++){
   const r=cos(Math.acos(edge)*i/6),p=[c*r,dome(c*r,s*r),s*r]
   put(base,k++,p,dn(p),p[1],r)
 }
 // Translate the neck across the shell, then rotate the entire shaft and cap together.
 function rotate([x,y,z]){
   const lateral=dx*x+dz*z,along=(ca-1)*lateral+sa*y
   return [x+dx*along,ca*y-sa*lateral,z+dz*along]
 }
 const axis=rotate([0,1,0]), radial=rotate([c,0,s])
 const shaft=(r,h)=>[dx*travel,.38,dz*travel].map((a,i)=>a+radial[i]*r+axis[i]*(h-.38))
 // Solve the intersection of each shaft generator with the curved shell.
 function seam(r){
   const p=shaft(r,.38);p[1]-=origin
   const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]/(height*height)+a[2]*b[2]
   const a=dot(axis,axis), b=dot(axis,p)
   return .38+(sqrt(max(0,b*b+a*(1-dot(p,p))))-b)/a
 }
 k=0
 const R=.329, blend=.235, outer=shaft(R+blend,seam(R+blend))
 for(let i=0;i<=10;i++){
   const [x,,z]=mix([edge*c,0,edge*s],outer,i/10)
   const p=[x,dome(x,z),z]
   put(body,k++,p,dn(p),p[1],hypot(x,z))
 }
 // Quarter-round transition tangent to the ellipsoid and the moving cylinder.
 for(let i=1;i<=20;i++){
   const u=i/20,r=R+blend*(1-u)**2.45,h=seam(r)+.20*u**2.45
   const p=shaft(r,h)
   put(body,k++,p,i===20?radial:null,p[1],r)
 }
 for(let i=0;i<cap.length;i++){
   const [r,h]=cap[i],[r0,h0]=cap[i-1]||[R,.84],[r1,h1]=cap[i+1]||cap[i]
   put(body,k++,shaft(r,h),rotate(norm([c*(h1-h0),r0-r1,s*(h1-h0)])),h,r)
 }
}
for(let i=1;i<body.length-1;i++)for(let j=0;j<N;j++)if(!body[i][j][1]){
 body[i][j][1]=cross(sub(body[i+1][j][0],body[i-1][j][0]),sub(body[i][(j+1)%N][0],body[i][(j+N-1)%N][0]))
}
render('Dome',base,place)
render('Stick',body,place)
if(ringAmount>0)render('Orbit',[1.57,1.045].map(r=>Array.from({length:200},(_,j)=>[[r*cos(PI*j/100),0,r*sin(PI*j/100)],[0,1,0],0,r])),v=>rz(v,rad(-8)).map((x,i)=>i===1?x+.12:x),200)
}
// Box filter in premultiplied space, then store straight RGBA in PNG.
function pixels(n,background){
 const step=size/n, data=Buffer.alloc(n*n*4)
 for(let y=0,k=0;y<n;y++)for(let x=0;x<n;x++){
   let r=0,g=0,b=0,a=0
   for(let j=y*step;j<(y+1)*step;j++)for(let i=x*step;i<(x+1)*step;i++){
     const p=(j*size+i)*4
     r+=buf[p];g+=buf[p+1];b+=buf[p+2];a+=buf[p+3]
     if(background && hypot(max(0,Math.abs((i+.5)/size-.5)-.293),max(0,Math.abs((j+.5)/size-.5)-.293))<=.207){
       let v=1-buf[p+3];r+=26*v;g+=3*v;b+=46*v;a+=v
     }
   }
   for(const v of [r,g,b])data[k++]=a?min(255,Math.round(v/a)):0
   data[k++]=Math.round(255*a/(step*step))
 }
 return data
}
function word(x){const b=Buffer.alloc(4);b.writeUInt32BE(x);return b}
function chunk(tag,...parts){
 const data=Buffer.concat([Buffer.from(tag),...parts])
 return Buffer.concat([word(data.length-4),data,word(crc32(data))])
}
function png(n,count,frame){
 const dims=Buffer.concat([word(n),word(n)])
 const parts=[Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',dims,Buffer.from([8,6,0,0,0]))]
 if(count>1)parts.push(chunk('acTL',word(count),word(1)))
 let seq=0
 for(let f=0;f<count;f++){
   if(count>1)parts.push(chunk('fcTL',word(seq++),dims,word(0),word(0),Buffer.from([0,1,0,60,0,0])))
   const rgba=frame(f), filtered=Buffer.alloc(rgba.length+n)
   for(let y=0,k=0,p=0;y<n;y++){
     filtered[k++]=1
     for(let x=0;x<n*4;x++,p++)filtered[k++]=rgba[p]-(x>=4?rgba[p-4]:0)
   }
   const data=deflateSync(filtered)
   parts.push(f?chunk('fdAT',word(seq++),data):chunk('IDAT',data))
 }
 return Buffer.concat([...parts,chunk('IEND')])
}
setup(1920)
depth.fill(-10)
draw(0,2)
fs.writeFileSync('assets/orbit-logo.png',png(640,1,()=>pixels(640,false)))
setup(2304)
depth.fill(-10)
draw(0,2)
const sizes=[16,24,32,48,64,96,128,256]
const icons=sizes.map(n=>png(n,1,()=>pixels(n,true)))
fs.writeFileSync('assets/orbit.png',icons.at(-1))
let offset=6+16*sizes.length
const entries=sizes.map((n,i)=>{
 const e=Buffer.from([n,n,0,0,1,0,32,0,0,0,0,0,0,0,0,0])
 e.writeUInt32LE(icons[i].length,8);e.writeUInt32LE(offset,12)
 offset+=icons[i].length
 return e
})
fs.writeFileSync('assets/orbit.ico',Buffer.concat([Buffer.from([0,0,1,0,sizes.length,0]),...entries,...icons]))
setup(960)
fs.writeFileSync('assets/gesture.png',png(320,112,f=>{
 buf.fill(0);depth.fill(-10)
 draw(f/60,0)
 return pixels(320,false)
}))
