{const $=id=>document.getElementById(id),wait=ms=>new Promise(r=>setTimeout(r,ms)),still=matchMedia("(prefers-reduced-motion: reduce)").matches;
const ic=(c,d)=>`<svg viewBox="0 0 24 24" fill="none" stroke="${c}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const bell='<path d="M6 10a6 6 0 0 1 12 0c0 6 2 7 2 7H4s2-1 2-7M10 21h4"/>';
const I={link:ic("#0b84fe",'<path d="M10 14a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.700-5.700l-1.300 1.300M14 10a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.700 5.700l1.300-1.300"/>'),note:ic("#e0a100",'<path d="M4 20h4L20 8l-4-4L4 16Z"/><path d="m13 7 4 4"/>'),voice:ic("#af52de",'<path d="M4 10v4M8 6v12M12 9v6M16 4v16M20 10v4"/>'),rem:ic("#ff9500",bell),ask:ic("#28a745",'<circle cx="11" cy="11" r="7"/><path d="m16 16 5 5"/>')};
/* ---- The page is the real app in a frame; app/index.html stands in for its server. ---- */
const pg=$("pg"),app=()=>pg.contentWindow.satchel,R=(...a)=>app().row(...a);
const ready=new Promise(r=>{const t=setInterval(()=>{if(pg.contentDocument?.querySelector("main button img")){clearInterval(t);r()}},60)});
const sunday=()=>(7-new Date().getDay())||7;
{const d=new Date();d.setDate(d.getDate()+sunday());$("sun").textContent=d.toLocaleDateString("en-US",{weekday:"long",month:"long",day:"numeric"})}
const find=id=>[...pg.contentDocument.querySelectorAll("main button img")].find(i=>i.src.endsWith(`img/${id}.svg`))?.parentElement;
/* ---- The scenes. ---- */
const ramen=["ramen","Menya Kou, late-night ramen","instagram.com"];
const A=[
{k:"link",label:"Send a link",type:"instagram.com/menyakou",me:{link:ramen},tap:1,card:()=>R(1,"link","https://instagram.com/p/menyakou",ramen[1],{image_ratio:1.91})},
{k:"note",label:"Send a thought",type:"gate code is 4417",tap:1,card:()=>R(20,"note","gate code is 4417")},
{k:"voice",label:"Send a voice note",me:{voice:"0:14"},tap:1,card:()=>R(21,"voice","note.m4a","front brake pads, about $280, before march")},
{k:"rem",label:"Set a reminder",type:"remind me to call mom sun at 5",reply:[{t:"got it, i’ll text you sunday at 5"}],card:()=>R(22,"note","call mom",null,{due_at:app().at(sunday(),17)})},
{k:"ask",label:"Ask for it back",type:"that noodle spot for when dan visits?",reply:[{t:"Menya Kou! here you go"},{link:ramen}],hit:1}];
const chat=$("chat"),cmp=$("cmp"),ct=cmp.firstElementChild;let run=0,auto=!still,busyVis=false;
const field=t=>{ct.textContent=t||"iMessage";cmp.classList.toggle("on",!!t)};
const trim=()=>{while(chat.children.length>12)chat.firstChild.remove()};
const say=m=>{const n=S.node(m);chat.append(n);trim();return n};
/* A round chip carries the save from the bubble to its card. */
const fly=async(from,to,icon)=>{const a=from.getBoundingClientRect(),b=to.getBoundingClientRect(),f=document.createElement("div");f.className="fly";f.innerHTML=icon;document.body.append(f);
const p=r=>[r.left+r.width/2-23,r.top+Math.min(r.height/2,60)-23],[ax,ay]=p(a),[bx,by]=p(b);
await f.animate([{transform:`translate(${ax}px,${ay}px) scale(.8)`,opacity:0},{opacity:1,offset:.15},{transform:`translate(${(ax+bx)/2}px,${Math.min(ay,by)-34}px)`,opacity:1,offset:.5},{opacity:1,offset:.85},{transform:`translate(${bx}px,${by}px) scale(.8)`,opacity:0}],{duration:560,easing:"cubic-bezier(.45,0,.2,1)"}).finished.catch(()=>{});f.remove()};
const slot=()=>{const f=pg.getBoundingClientRect(),m=pg.contentDocument.querySelector("main > .overflow-y-auto > div").getBoundingClientRect(),pad=parseFloat(getComputedStyle(pg).paddingLeft),w=pg.contentWindow.innerWidth;return{getBoundingClientRect:()=>({left:f.left+pad+m.left,top:f.top+m.top,width:m.width/(w>=1000?4:w>=700?3:2),height:90})}};
const seed=()=>{chat.replaceChildren(...[{st:"Yesterday 6:12 PM"},{me:1,t:"mia likes peonies, not roses",tap:"👍"},{st:"Today 9:41 AM"}].map(S.node))};
/* Every play takes a new run id; a stale run stops at its next step. */
async function play(i){const id=++run,ok=()=>id===run,s=A[i];document.querySelectorAll(".fly").forEach(f=>f.remove());chat.querySelectorAll(".ty").forEach(t=>t.closest(".m").remove());[...$("try").children].forEach((b,j)=>b.ariaPressed=String(j===i));
if(s.hit&&!app().has(s.hit))app().push(A[0].card());
if(s.type){if(still)field("");else{const step=s.type.length>26?3:2;for(let n=step;n<s.type.length+step;n+=step){field(s.type.slice(0,n));await wait(46);if(!ok())return}await wait(220);if(!ok())return}}
field("");const b=say({me:1,...(s.me||{t:s.type})});
if(s.card){if(still)app().push(s.card());else{await wait(200);if(!ok())return;await fly(b.querySelector(".b"),slot(),I[s.k]);if(!ok())return;app().push(s.card())}}
if(s.tap){await wait(180);if(!ok())return;S.react(b,"👍")}
for(const r of s.reply||[]){if(!r.link){const t=say({typing:1});await wait(still?0:650);if(!ok())return;t.remove()}say(r);await wait(still?0:260);if(!ok())return}
if(s.hit)find(s.hit)?.firstElementChild?.parentElement.animate([{boxShadow:"0 0 0 0 #0b84fe00"},{boxShadow:"0 0 0 3px #0b84fe",offset:.1},{boxShadow:"0 0 0 3px #0b84fe",offset:.85},{boxShadow:"0 0 0 3px #0b84fe00"}],{duration:3000});
await wait(s.reply?3000:1900);if(!ok()||!auto||!busyVis)return;
if(i===A.length-1){seed();app().reset()}play((i+1)%A.length)}
A.forEach((s,i)=>{const b=document.createElement("button");b.type="button";b.ariaPressed="false";b.innerHTML=`<i>${I[s.k]}</i>${s.label}`;b.onclick=()=>{auto=false;ready.then(()=>play(i))};$("try").append(b)});
seed();
ready.then(()=>{if(still){say({me:1,link:ramen,tap:"👍"});app().push(A[0].card());say({me:1,t:"gate code is 4417",tap:"👍"});app().push(A[1].card())}
else new IntersectionObserver(([e])=>{const was=busyVis;busyVis=e.isIntersecting;if(busyVis&&!was&&auto){seed();app().reset();play(0)}},{threshold:.15}).observe($("stage"))});
/* ---- Feature boxes loop while on screen. ---- */
const F=[["Find it in your own words","Half a memory is enough.",[{me:1,t:"what was that stretch for my hips"},{t:"this one, from august"},{link:["stretch","10 min hip flexor routine","youtube.com"]}]],
["It hears your voice notes","Ask about what you said, not when you said it.",[{me:1,voice:"0:14",react:"👍"},{st:"Thursday 8:12 AM"},{me:1,t:"what did the mechanic say?"},{t:"front brake pads, about $280, before march"}]],
["Tell it once","It remembers you, and how you like your replies.",[{me:1,t:"i’m vegetarian btw",react:"👍"},{me:1,t:"dinner spots i saved?"},{t:"1. Pico Taqueria\n2. Greenhouse"}]]];
F.forEach(([h,d,m],i)=>{const a=document.createElement("article");a.innerHTML=`<div class="bx c"><div class="chat"></div></div><h3>${h}</h3><p>${d}</p>`;$("boxes").append(a);const c=a.querySelector(".chat");c.replaceChildren(...m.map(x=>S.node({...x,tap:x.react})));if(still)return;let on=false,busy=false;
const loop=async()=>{if(busy)return;busy=true;await wait(400+i*700);while(on){c.classList.add("off");await wait(200);c.replaceChildren();c.classList.remove("off");for(const x of m){if(!x.me&&!x.st&&!x.link){const t=S.node({typing:1});c.append(t);await wait(800);t.remove()}const n=S.node(x);c.append(n);if(x.react){await wait(600);S.react(n,x.react)}await wait(1000)}await wait(5200)}busy=false};
new IntersectionObserver(([e])=>{on=e.isIntersecting;if(on)loop()},{threshold:.5}).observe(a)})}
