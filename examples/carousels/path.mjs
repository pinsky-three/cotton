import {writeFileSync} from 'node:fs';
const {PI,cos,sin}=Math;
const frames = 19;
function view(t) {
  const d=(1-cos(t))/2;
  return [
    .01 + .43*sin(t) - .31*d,
    .01 - .665*d + .04*sin(t),
    -.82 + 1.93*d - .10*sin(t),
    .443 + .30*sin(t) + .155*d,
    .0171 + .017*d + .013*sin(t),
    (1.94-t+2*PI)%(2*PI),
    1.67 + .25*sin(t) + 1.46*d,
    1.57 - .14*sin(t) + .215*d + .165*sin(2*t)
  ];
}
const rows=['real,imaginary,twist,inner,outer,phase,rotation,scale'];
for(let i=0;i<frames;i++)rows.push(view(2*PI*i/frames).map(n=>n.toFixed(6)).join(','));
writeFileSync('views.csv',rows.join('\n')+'\n');
