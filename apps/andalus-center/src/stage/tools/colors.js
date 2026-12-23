/* Runs inside the design page for one colour set, light or dark, lamp on or off: every colour the stage uses, resolved
   by the browser. Returns [scene colours, [body, flat body, mirror, flat mirror]]; colours as rrggbb or rrggbbaa. */
(()=>{
const g=document.querySelector('.stage .sc'),NS='http://www.w3.org/2000/svg',cv=document.createElement('canvas').getContext('2d',{willReadFrequently:true});
const hex=c=>{cv.clearRect(0,0,1,1);cv.fillStyle='#000';cv.fillStyle=c;cv.fillRect(0,0,1,1);const d=cv.getImageData(0,0,1,1).data,a=d[3];return [...d].slice(0,a==255?3:4).map(n=>n.toString(16).padStart(2,'0')).join('')};
const el=cls=>{const e=document.createElementNS(NS,'g');if(cls)e.setAttribute('class',cls);g.appendChild(e);return e};
const get=(e,v)=>{e.style.color=v;return hex(getComputedStyle(e).color)};
const S={},s=el('');
for(const n of 'dUmb dBeam eGl eWire eLampT eLampS eBulb dLamp room g0 g1 g2 g3 ink ink2 acc accInk need needInk hair'.split(' '))S[n]=get(s,`var(--${n})`);
const st=(id,n)=>{const a=[...document.getElementById(id).children];S['#'+n+'0']=hex(getComputedStyle(a[0]).stopColor);S['#'+n+'1']=hex(getComputedStyle(a[a.length-1]).stopColor)};
st('tray','tray');st('shell','shell');st('scr','scr');for(const h of ['live','hot'])for(const f of ['','t','f'])st(`h-${h}${f}`,h+f);
const L=['lit','lit up','lit','lit up rf'].map(c=>{const e=el(c),o={};
 for(const n of 'line fTop fSide fFront fBoard fIn ink ink2 acc live hot'.split(' '))o[n]=get(e,`var(--${n})`);
 o.charge=get(e,'color-mix(in srgb,var(--live) 34%,var(--fSide))');o.pipe=get(e,'color-mix(in srgb,var(--line) 22%,var(--fSide))');
 for(const h of ['live','hot'])o['pipe'+h]=get(e,`color-mix(in srgb,var(--${h}) 46%,var(--fSide))`);return o});
return JSON.stringify([S,L])})()
