{const $=id=>document.getElementById(id),wait=ms=>new Promise(r=>setTimeout(r,ms)),still=matchMedia("(prefers-reduced-motion: reduce)").matches;
const stage=$("stage"),chat=$("chat"),cmp=$("cmp"),ct=cmp.firstElementChild,pg=$("pg"),app=()=>pg.contentWindow.satchel;
const ready=new Promise(r=>{const t=setInterval(()=>{if(pg.contentDocument?.querySelector("main button img")){clearInterval(t);r()}},60)});
const sunday=(7-new Date().getDay())||7;{const d=new Date();d.setDate(d.getDate()+sunday);$("sun").textContent=d.toLocaleDateString("en-US",{weekday:"long",month:"long",day:"numeric"})}
const ramen=["ramen","Menya Kou, late-night ramen","instagram.com"],saveRamen=()=>app().push(app().row(1,"link","https://instagram.com/p/menyakou",ramen[1],{image_ratio:1.91}));
const field=t=>{ct.textContent=t||"iMessage";cmp.classList.toggle("on",!!t)},say=m=>{const n=S.node(m);chat.append(n);return n},focus=x=>{stage.dataset.on=x};
/* Each step plays alone in an empty thread. `p` pauses, and throws if a newer step took over. */
const STEPS=[
["Text it","Send a link, a photo, or a thought. It lands on your page.",async p=>{app().reset();await type("instagram.com/menyakou",p);const b=say({me:1,link:ramen});await p(700);S.react(b,"👍");await p(700);focus("page");await p(420);saveRamen();await p(3400)}],
["Ask for it","Describe it however you remember it.",async p=>{if(!app().has(1))saveRamen();await type("what was that noodle spot?",p);say({me:1,t:"what was that noodle spot?"});await reply("Menya Kou! here you go",p);await p(350);say({link:ramen});await p(3600)}],
["Get reminded","Satchel texts you when it’s time.",async p=>{await type("remind me to call mom sunday at 5",p);say({me:1,t:"remind me to call mom sunday at 5"});await reply("got it, i’ll text you then",p);await p(800);focus("page");await p(420);app().push(app().row(22,"note","call mom",null,{due_at:app().at(sunday,17)}));await p(2200);focus("phone");await p(600);say({st:"Sunday 5:00 PM"});await p(400);say({t:"hey! time to call mom 📞"});await p(3600)}]];
const type=async(t,p)=>{if(still)return;for(let n=1;n<=t.length;n++){field(t.slice(0,n));await p(48)}await p(380);field("")};
const reply=async(t,p)=>{await p(450);if(!still){const n=say({typing:1});await p(900);n.remove()}say({t})};
const buttons=STEPS.map(([h,d],i)=>{const b=document.createElement("button");b.type="button";b.ariaPressed=String(!i);b.innerHTML=`<b>${h}</b><span>${d}</span>`;b.onclick=()=>{auto=false;ready.then(()=>play(i))};$("steps").append(b);return b});
let run=0,auto=true,seen=false;
async function play(i){const id=++run,p=async ms=>{if(!still)await wait(ms);if(id!==run)throw 0};
buttons.forEach((b,j)=>b.ariaPressed=String(i===j));field("");focus("phone");
try{chat.classList.add("off");await p(chat.childElementCount?220:0);chat.replaceChildren(S.node({st:"Today 9:41 AM"}));chat.classList.remove("off");await p(500);await STEPS[i][2](p)}catch(e){if(e)throw e;return}
if(still)return focus("both");if(auto&&seen)play((i+1)%STEPS.length)}
ready.then(()=>{if(still)return play(0);new IntersectionObserver(([e])=>{const was=seen;seen=e.isIntersecting;if(seen&&!was&&auto)play(0);else if(!seen&&was&&auto)run++},{threshold:.3}).observe(stage)});
/* Feature boxes play in once, then hold still. */
const F=[["#e0efff","Save with a text","Links, photos, videos, PDFs, contacts, places, notes. A 👍 means it’s saved.",[{me:1,link:["apt","2BR with balcony","maplecourtapts.com"],tap:"👍"},{me:1,t:"gate code is 4417",tap:"👍"}]],
["#e6f6e7","Find it in your own words","Even half a memory is enough.",[{me:1,t:"that stretch for my hips?"},{t:"this one, from october"},{link:["stretch","10 min hip flexor routine","youtube.com"]}]],
["#fff0db","Get a text when it’s time","Set a reminder once or have it repeat.",[{me:1,t:"remind me to water the plants every friday"},{t:"got it, every friday"},{st:"Friday 9:00 AM"},{t:"plants! 🪴"}]],
["#efe9ff","Ask about a voice note","Satchel transcribes it, so you can ask about it later.",[{me:1,voice:"0:14",tap:"👍"},{st:"Thursday 8:12 AM"},{me:1,t:"what did the mechanic say?"},{t:"front brake pads, about $280, before march"}]],
["#ffe7ed","Tell it once","It remembers you, and how you like your replies.",[{me:1,t:"i’m vegetarian. keep replies short please",tap:"👍"},{me:1,t:"dinner spots i saved?"},{t:"1. Pico Taqueria\n2. Greenhouse"}]],
["#e4f5f7","Browse every save","Search and filter your page. Private unless you make it public.",[{me:1,t:"send me my page"},{t:"here’s your page"},{link:["page","sam’s satchel","sam.textsatchel.com"]}]]];
const io=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){io.unobserve(e.target);e.target.classList.add("in")}}),{threshold:.3});
for(const[c,h,d,m]of F){const a=document.createElement("article");a.innerHTML=`<div class="chat tone" style="--tone:${c}"></div><h3>${h}</h3><p>${d}</p>`;a.firstChild.append(...m.map((x,i)=>{const n=S.node(x);n.style.setProperty("--i",i);return n}));$("boxes").append(a);io.observe(a.firstChild)}}
