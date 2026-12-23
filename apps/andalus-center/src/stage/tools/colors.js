/* Runs inside the design page of the courtyard (home), by night or by day: every colour the drawing uses, resolved by
   the browser. Returns [scene colours, colours of the machine]; as rrggbb or rrggbbaa. */
(()=>{
const g=document.querySelector('svg.mach g'),NS='http://www.w3.org/2000/svg',cv=document.createElement('canvas').getContext('2d',{willReadFrequently:true});
const hex=c=>{cv.clearRect(0,0,1,1);cv.fillStyle='#000';cv.fillStyle=c;cv.fillRect(0,0,1,1);const d=cv.getImageData(0,0,1,1).data,a=d[3];return [...d].slice(0,a==255?3:4).map(n=>n.toString(16).padStart(2,'0')).join('')};
const e=document.createElementNS(NS,'g');g.appendChild(e);
const get=v=>{e.style.color=v;return hex(getComputedStyle(e).color)};
const S={};
const m={dUmb:'dim',dLamp:'beam',room:'floor',g0:'floor',g1:'floor',g2:'room1',g3:'room0',ink:'ink',ink2:'ink2',acc:'act',accInk:'actink',need:'clay',needInk:'claybg',hair:'in2'};
for(const [k,v] of Object.entries(m))S[k]=get(`var(--${v})`);
for(const [id,n] of [['tray','tray'],['shell','shell'],['scr','scr'],...['live','hot'].flatMap(h=>['','t','f'].map(f=>[`h-${h}${f}`,h+f]))]){const x=document.getElementById(id);if(!x)continue;const a=[...x.children];S['#'+n+'0']=hex(getComputedStyle(a[0]).stopColor);S['#'+n+'1']=hex(getComputedStyle(a[a.length-1]).stopColor)}
const o={};for(const n of 'line fTop fSide fFront fBoard fIn ink ink2 live hot'.split(' '))o[n]=get(`var(--${n})`);o.acc=get('var(--act)');
o.charge=get('color-mix(in srgb,var(--live) 34%,var(--fSide))');o.pipe=get('color-mix(in srgb,var(--line) 22%,var(--fSide))');for(const h of ['live','hot'])o['pipe'+h]=get(`color-mix(in srgb,var(--${h}) 46%,var(--fSide))`);
for(const [k,v] of Object.entries({'#shell0':'fSide','#shell1':'fFront','#scr0':'w0','#scr1':'w2'}))S[k]=get(`var(--${v})`);
return JSON.stringify([S,o])})()
