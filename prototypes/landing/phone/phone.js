{const F=[
["Save anything","Links, photos, files, thoughts.",[{me:1,link:["apt","2BR with balcony","maplecourtapts.com"],react:"👍"},{me:1,t:"gate code is 4417 for the tour",react:"👍"},{me:1,file:["lease-draft.pdf","PDF · 240 KB"],react:"👍"}]],
["Find it your way","Ask like you’d ask a friend.",[{me:1,t:"my back is killing me. what was that stretch video"},{t:"this one, from august"},{link:["stretch","10 min hip flexor routine","youtube.com"]},{me:1,t:"lifesaver",react:"❤️"}]],
["Get reminded","Once, or on repeat.",[{me:1,t:"remind me to move the car at 7:45 tomorrow"},{t:"got it, 7:45 am PT tomorrow"},{st:"Tomorrow 7:45 AM"},{t:"hey! time to move the car 🚗"}]],
["Send a voice note","It hears what’s in it.",[{me:1,voice:"0:14",react:"👍"},{st:"Thursday 8:12 AM"},{me:1,t:"what did the mechanic say again?"},{t:"front brake pads, about $280, before march"}]],
["Tell it once","It remembers you, too.",[{me:1,t:"i’m vegetarian btw",react:"👍"},{me:1,t:"dinner spots i saved?"},{t:"1. Pico Taqueria\n2. Greenhouse"}]]];
const pk=document.getElementById("pk"),chat=document.getElementById("chat"),still=matchMedia("(prefers-reduced-motion: reduce)").matches;let run=0,auto=!still;
const wait=ms=>new Promise(r=>setTimeout(r,ms));
/* Each play takes a new run id. A stale run stops at its next step, so fast clicks never stack. */
async function play(i){const id=++run,ok=()=>id===run;[...pk.children].forEach((b,j)=>{b.ariaSelected=String(j===i);b.tabIndex=j===i?0:-1});
if(still){chat.replaceChildren(...F[i][2].map(m=>S.node({...m,tap:m.react})));return}
chat.classList.add("off");await wait(160);if(!ok())return;chat.replaceChildren();chat.classList.remove("off");
for(const m of F[i][2]){if(!m.me&&!m.st&&!m.link){const t=S.node({typing:1});chat.append(t);await wait(750);if(!ok())return;t.remove()}
const n=S.node(m);chat.append(n);if(m.react){await wait(520);if(!ok())return;S.react(n,m.react)}await wait(m.st?500:820);if(!ok())return}
await wait(3200);if(ok()&&auto)play((i+1)%F.length)}
F.forEach(([h,d],i)=>{const b=document.createElement("button");b.role="tab";b.setAttribute("aria-controls","sc");b.innerHTML=`<b>${h}</b><span>${d}</span>`;b.onclick=()=>{auto=false;play(i)};pk.append(b)});
pk.onkeydown=e=>{const d={ArrowDown:1,ArrowUp:-1}[e.key];if(!d)return;e.preventDefault();auto=false;const n=([...pk.children].indexOf(document.activeElement)+d+F.length)%F.length;pk.children[n].focus();play(n)};
play(0)}
