/* Runs inside the design page (index.html?page=home&machine=…): one machine as a flat display list.
   Everything is drawn again at K units per millimetre around 0,0, so the numbers do not depend on a window size.
   Coordinates in the result: hundredths of a millimetre of the drawing plane divided by 2 (Q per unit). */
(()=>{
Array.prototype.get=()=>null; // scene() hides the page's own q behind a point when case fans have no reading
const K=20,Q=50,NS='http://www.w3.org/2000/svg',S0=scene('h'),m0=S0.m,awake=q.get('awake')=='1';
const H={cpu:'Hcpu',ram:'Hram',ssd:'Hssd'};
if(kind=='tower'||kind=='neutral'||awake)H.gpu='Hgpu';
const again=z=>m0.again({x:0,y:0,k:K,heat:H,sel:'',charge:1,...(awake?{asleep:0}:{}),...z});
const I=n=>Math.round(n/K*Q)||0;
/* ---- paths to absolute M L C Z, in the element's own coordinates ---- */
function arc(x1,y1,rx,ry,phi,fa,fs,x2,y2){
 if(!rx||!ry||(x1==x2&&y1==y2))return [['L',x2,y2]];
 phi*=Math.PI/180;const cp=Math.cos(phi),sp=Math.sin(phi),dx=(x1-x2)/2,dy=(y1-y2)/2,xp=cp*dx+sp*dy,yp=-sp*dx+cp*dy;
 rx=Math.abs(rx);ry=Math.abs(ry);const l=xp*xp/rx/rx+yp*yp/ry/ry;if(l>1){rx*=Math.sqrt(l);ry*=Math.sqrt(l)}
 let n=rx*rx*ry*ry-rx*rx*yp*yp-ry*ry*xp*xp,d=rx*rx*yp*yp+ry*ry*xp*xp,co=(fa==fs?-1:1)*Math.sqrt(Math.max(0,n/d));
 const cxp=co*rx*yp/ry,cyp=-co*ry*xp/rx,cx=cp*cxp-sp*cyp+(x1+x2)/2,cy=sp*cxp+cp*cyp+(y1+y2)/2;
 const t1=Math.atan2((yp-cyp)/ry,(xp-cxp)/rx);let dt=Math.atan2((-yp-cyp)/ry,(-xp-cxp)/rx)-t1;
 if(fs&&dt<0)dt+=2*Math.PI;if(!fs&&dt>0)dt-=2*Math.PI;
 const k=Math.max(1,Math.ceil(Math.abs(dt)/(Math.PI/2)-1e-6)),st=dt/k,al=4/3*Math.tan(st/4),out=[];
 const pt=a=>[cx+rx*Math.cos(a)*cp-ry*Math.sin(a)*sp,cy+rx*Math.cos(a)*sp+ry*Math.sin(a)*cp],dr=a=>[-rx*Math.sin(a)*cp-ry*Math.cos(a)*sp,-rx*Math.sin(a)*sp+ry*Math.cos(a)*cp];
 for(let i=0;i<k;i++){const a=t1+i*st,b=a+st,p=pt(a),e=pt(b),u=dr(a),v=dr(b);out.push(['C',p[0]+al*u[0],p[1]+al*u[1],e[0]-al*v[0],e[1]-al*v[1],e[0],e[1]])}
 return out}
function norm(d){const t=d.match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/g);let i=0,x=0,y=0,sx=0,sy=0,c='',o=[];const n=()=>+t[i++];
 while(i<t.length){if(/[a-zA-Z]/.test(t[i]))c=t[i++];const r=c>='a',C=c.toUpperCase(),X=r?x:0,Y=r?y:0;
  if(C=='Z'){o.push(['Z']);x=sx;y=sy;continue}
  if(C=='M'){x=n()+X;y=n()+Y;sx=x;sy=y;o.push(['M',x,y]);c=r?'l':'L'}
  else if(C=='L'){x=n()+X;y=n()+Y;o.push(['L',x,y])}
  else if(C=='H'){x=n()+X;o.push(['L',x,y])}
  else if(C=='V'){y=n()+Y;o.push(['L',x,y])}
  else if(C=='C'){const a=[n()+X,n()+Y,n()+X,n()+Y,n()+X,n()+Y];o.push(['C',...a]);x=a[4];y=a[5]}
  else if(C=='Q'){const a=[n()+X,n()+Y,n()+X,n()+Y];o.push(['C',x+(a[0]-x)*2/3,y+(a[1]-y)*2/3,a[2]+(a[0]-a[2])*2/3,a[3]+(a[1]-a[3])*2/3,a[2],a[3]]);x=a[2];y=a[3]}
  else if(C=='A'){const [rx,ry,p,fa,fs]=[n(),n(),n(),n(),n()],ex=n()+X,ey=n()+Y;o.push(...arc(x,y,rx,ry,p,fa,fs,ex,ey));x=ex;y=ey}
  else throw Error('path command '+c)}
 return o}
const ell=(x,y,rx,ry)=>`M${x-rx} ${y}A${rx} ${ry} 0 1 1 ${x+rx} ${y}A${rx} ${ry} 0 1 1 ${x-rx} ${y}Z`;
function dOf(e){const g=n=>+(e.getAttribute(n)||0);
 if(e.tagName=='path')return e.getAttribute('d');
 if(e.tagName=='circle')return ell(g('cx'),g('cy'),g('r'),g('r'));
 if(e.tagName=='ellipse')return ell(g('cx'),g('cy'),g('rx'),g('ry'));
 if(e.tagName=='rect'){const r=Math.min(g('rx'),g('width')/2,g('height')/2),x=g('x'),y=g('y'),w=g('width'),h=g('height');return r?rr(x,y,w,h,r):`M${x} ${y}H${x+w}V${y+h}H${x}Z`}
 throw Error('element '+e.tagName)}
/* relative whole numbers: m l c z */
function enc(segs,A,fx=I){let px=0,py=0,sx=0,sy=0,o='';const P=(x,y)=>[fx(A.a*x+A.c*y+A.e),fx(A.b*x+A.d*y+A.f)];
 for(const s of segs){if(s[0]=='Z'){o+='z';px=sx;py=sy;continue}const a=[];let q0=[px,py];
  for(let i=1;i<s.length;i+=2){q0=P(s[i],s[i+1]);a.push(q0[0]-px,q0[1]-py)}
  o+=s[0].toLowerCase()+a.map((n,i)=>(i&&n>=0?' ':'')+n).join('');[px,py]=q0;if(s[0]=='M'){sx=px;sy=py}}
 return o}
const paint=p=>{if(!p||p=='none')return '-';let r=p.replace(/\s+/g,'');if(r=='#000')return '-';const c1=p.match(/^color-mix\(in srgb,var\(--(\w+)\) (46|22)%,var\(--fSide\)\)$/);if(c1)return c1[2]=='46'?'pipe'+c1[1]:'pipe';const v=r.match(/^var\(--(\w+)\)$/);if(v)return v[1];const u=r.match(/^url\(#h-(.+)\)$/);if(u)return '#'+u[1];const w=r.match(/^url\(#(.+)\)$/);if(w)return '#'+w[1];return r};
const M6=(A,s)=>[A.a,A.b,A.c,A.d,A.e,A.f].map(n=>+(n*s).toFixed(4)).join(',');
const SKIP=/^(shade|beam|#lit|#fall|#low|#pool)$/;
const host=document.createElementNS(NS,'svg');host.innerHTML='<g class="sc st-D st-E"><g class="lit"></g></g>';document.body.appendChild(host);const slot=host.firstChild.firstChild;
const mat=e=>{const t=e.transform.baseVal.consolidate();return t?t.matrix:host.createSVGMatrix()};
function walk(svg){slot.innerHTML=svg;const out=[];
 const rec=(e,A)=>{const t=e.tagName;if(t=='defs'||t=='clipPath'||t.endsWith('Gradient')||t=='filter')return;A=A.multiply(mat(e));
  if(e.getAttribute('filter'))return;
  const clip=e.getAttribute('clip-path'),op=e.getAttribute('opacity');
  if(t=='g'){if(!e.children.length)return;
   if(clip){const p=slot.querySelector(clip.slice(4,-1)).firstElementChild;out.push({c:'K '+enc(norm(dOf(p)),p.transform.baseVal.numberOfItems?mat(p):host.createSVGMatrix())})}
   if(op&&+op<1)out.push({c:'G '+op});for(const x of e.children)rec(x,A);if(op&&+op<1)out.push({c:'g'});if(clip)out.push({c:'k'});return}
  const a=(n,d)=>e.getAttribute(n)??d;let f=paint(a('fill','#000')),s=paint(a('stroke','none')),sw=+a('stroke-width',1),so=a('stroke-opacity','1'),fo=+a('fill-opacity',1)*(op?+op:1);
  if(SKIP.test(f))f='-';if(SKIP.test(s)||sw<=0||so==='0'||so.includes('var'))s='-';if(fo==0)f='-';so=+(+so*(op?+op:1)).toFixed(4);fo=+fo.toFixed(4);
  if(f=='-'&&s=='-')return;
  const d=dOf(e),segs=norm(d),fixed=a('vector-effect')=='non-scaling-stroke',flat1=Math.abs(A.a-1)<1e-9&&Math.abs(A.b)<1e-9&&Math.abs(A.c)<1e-9&&Math.abs(A.d-1)<1e-9;
  const grad=f[0]=='#'||s[0]=='#';let bm='';if(grad){const b=e.getBBox();bm=M6(A.multiply(host.createSVGMatrix().translate(b.x,b.y).scaleNonUniform(b.width||1,b.height||1)),1/K)}
  const r={d,A,f,fo,s,sw,so,fx:[]};
  if(a('fill-rule')=='evenodd')r.fx.push('e');if(grad)r.fx.push('b'+bm);
  if(s!='-'){if(a('stroke-linecap')=='round')r.fx.push('r');if(a('stroke-linejoin')=='round')r.fx.push('j');if(a('stroke-dasharray'))r.fx.push('d'+a('stroke-dasharray').replace(' ',','));
   if(!fixed&&!flat1){r.local=1;r.fx.push('m'+M6(A,1/K))}}
  /* the charge of the battery: one path per cell, filled as far as the charge goes */
  if(/^color-mix\(insrgb,var\(--live\)34%/.test(f)){const b=e.getBBox();r.f='charge';r.fx.push('b'+M6(A.multiply(host.createSVGMatrix().translate(b.x,b.y).scaleNonUniform(b.width,b.height)),1/K))}
  r.path=r.local?enc(segs,host.createSVGMatrix(),n=>Math.round(n*Q)||0):enc(segs,A);out.push(r)};
 for(const x of [...slot.children])rec(x,host.createSVGMatrix());
 /* a body pulled up in many thin layers of the same outline: one line with the way it is pulled */
 const res=[];for(let i=0;i<out.length;i++){const e=out[i];if(e.c){res.push(e.c);continue}
  let j=i;const same=(x,y)=>y&&!y.c&&x.d==y.d&&x.f==y.f&&y.s=='-'&&x.fo==y.fo&&x.fo==1&&['a','b','c','d'].every(k=>Math.abs(x.A[k]-y.A[k])<1e-4);
  while(same(e,out[j+1])&&(j==i||Math.hypot(out[j+1].A.e-out[j].A.e-(out[j].A.e-out[j-1].A.e),out[j+1].A.f-out[j].A.f-(out[j].A.f-out[j-1].A.f))<.2*K/4))j++;
  if(j-i>=2)e.fx.push(`l${I(out[j].A.e-e.A.e)},${I(out[j].A.f-e.A.f)}`);else j=i;
  res.push(`E ${e.f} ${e.fo} ${e.s} ${e.sw} ${e.so} ${e.fx.join(';')||'-'} ${e.path}`);i=j}
 return res}
/* ---- the drawing, its mirror image, the faces the lamp lights ---- */
const m=again({}),b=geoOf(kind,m),kk=thinOf(kind,m),f0={laptop:3,mini:3,handheld:3}[kind]??b.floor,P=m.P;
const body=walk(m.svg);let mirror=walk(again({flip:1,id:'hr',y:-2*f0*b.C*K}).svg);
const lights=walk((b.tops||[]).map(t=>b.top(t.v,`<path fill-rule="evenodd" d="${t.d}" fill="url(#fc)" ${t.o?`opacity="${t.o}"`:''}/><path d="${t.rim||t.d}" fill="none" stroke="url(#eg)" stroke-width="1.7" vector-effect="non-scaling-stroke"/>`)).join('')
 +(b.falls||[]).map(t=>`<g transform="${t.m}"><path fill-rule="evenodd" d="${t.d}" fill="url(#fl)" ${t.o?`fill-opacity="${t.o}"`:''}/></g>`).join(''));
const [u0,u1,w0,w1]={tower:[0,440,0,222],handheld:[0,300,0,132],aio:[0,520,0,26]}[kind]||[0,Math.max(...b.solids[0].map(p=>p[0])),0,Math.max(...b.solids.filter(q=>q.some(p=>p[1]==0)).flat().map(p=>p[2]))];
const xy=p=>[I(p[0]),I(p[1])],a=P(u0,f0,w1),c0=P(u1,f0,w1),e=P(u1,f0,w0);
/* the mirror image fades out: nothing below its reach is kept */
const reach=REACH[kk]*1.45/({tower:.95,laptop:1.17,thin:1.26,mini:2.12,handheld:1.75,aio:.97,neutral:1.24}[kk]),g1=(c0[1]-a[1])/(c0[0]-a[0]),g2=(e[1]-c0[1])/(e[0]-c0[0]);
const far=l=>{if(l[0]!='E')return false;const f=l.split(' '),path=f.slice(7).join(' ');if(f[6].includes('m'))return false;let x=0,y=0,sx=0,sy=0,min=1e9;const w=(x,y)=>{const X=x/Q,Y=y/Q,ax=c0[0]/K,ay=c0[1]/K;const s=X<ax?g1:g2;min=Math.min(min,Y-(ay+(X-ax)*s))};
 for(const t of path.match(/[mlcz][^mlcz]*/g)){const n=(t.slice(1).match(/-?\d+/g)||[]).map(Number);if(t[0]=='z'){x=sx;y=sy;continue}for(let i=0;i<n.length;i+=2)w(x+n[i],y+n[i+1]);x+=n[n.length-2];y+=n[n.length-1];if(t[0]=='m'){sx=x;sy=y}}
 return min>reach+3};
mirror=mirror.filter(l=>!far(l));
const pt=l=>'M'+l.map(q=>q.join(' ')).join('L')+'Z',fm=(b.mirror||[]).find(x=>x.d);
const foot=fm?b.top(f0,`<path d="${fm.d}"/>`):`<path d="${pt(hullOf(b.solids[0].filter(p=>p[1]<=Math.min(...b.solids[0].map(q=>q[1]))+1).map(p=>P(p[0],f0,p[2]))))}"/>`;
const footD=walk(foot.replace('<path ','<path fill="var(--dUmb)" '))[0].split(' ').slice(7).join(' ');
/* ---- where things are ---- */
const o0=m0.o,k0=o0.k,rel=p=>[I((p[0]-o0.x)/k0*K),I((p[1]-o0.y)/k0*K)];
const off=46+({laptop:24,mini:16,handheld:34}[kind]||0),tags={};
for(const t of S0.t)if(t.line){const n=t.line.match(/M([-\d.]+) ([-\d.]+)L([-\d.]+) ([-\d.]+)/).slice(1).map(Number);const pid=t.pid||'gpu';tags[pid=='bat'?'battery':pid]={side:t.sd,at:rel([n[0],n[1]]),y:I((t.y-o0.y)/k0*K),ex:kind=='handheld'?I((n[2]-o0.x)/k0*K):0}}
if(!tags.fans){if(kind=='tower'){if(nfans)tags.fans={side:'r',at:xy(P(440,104+(3-nfans)*58.5+30,60)),y:I((oy(560)-o0.y)/k0*K),ex:0}}
 else if(kind=='laptop'&&nfans)tags.fans={side:'l',at:xy(m.at.fan1),y:I((oy(hasG?120:248)-o0.y)/k0*K),ex:0}}
const O=outlines({P}),areas={};for(const [n,z] of Object.entries(O))if(!(kind=='laptop'&&n=='fans'&&!nfans)){areas[n=='bat'?'battery':n]={d:enc(norm(z.d),host.createSVGMatrix()),in:kind=='tower'&&n=='fans'?(()=>{const ring=(g,r)=>hullOf([...Array(28)].map((_,i)=>g(r*Math.cos(i*Math.PI/14),r*Math.sin(i*Math.PI/14))));return enc(norm([ring((x,y)=>P(175,355+x,116+y),56),ring((x,y)=>P(8,378+x,118+y),58)].map(pt).join('')),host.createSVGMatrix())})():'',clip:!!z.clip}}
if(kind=='tower'){const f=[...Array(28)].map((_,i)=>[56*Math.cos(i*Math.PI/14),56*Math.sin(i*Math.PI/14)]);if(!areas.fans)areas.fans=null}
const cl=body.find(l=>l[0]=='K');
const meta={kind,thin:kk=='thin',gpu:hasG,gpufans:kind=='tower'?ngpu:0,fans:nfans,awake,x:(o0.x-SW/2)/kf,y:(o0.y-off)/kf,off,k:k0/kf,s:+b.S.toFixed(6),f0,z0:({tower:.95,laptop:1.17,thin:1.26,mini:2.12,handheld:1.75,aio:.97,neutral:1.24}[kk]),reach:REACH[kk],up:!!b.up,
 a:xy(a),c0:xy(c0),e:xy(e),mid:xy(P((u0+u1)/2,f0,(w0+w1)/2)),solids:b.solids,foot:footD,clip:kind=='tower'?cl.slice(2):'',tags,areas,mark:{disk:rel(S0.ssd)}};
if(!meta.areas.fans)delete meta.areas.fans;
return JSON.stringify({meta,body,mirror,lights})})()
