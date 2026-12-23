{const ic=(c,d)=>`<svg viewBox="0 0 24 24" fill="none" stroke="${c}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const I={Links:ic("#0b84fe",'<path d="M10 14a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.700-5.700l-1.300 1.300M14 10a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.700 5.700l1.300-1.300"/>'),
Photos:ic("#ff375f",'<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.800"/><path d="m21 16-5-5-9 9"/>'),
"Voice notes":ic("#af52de",'<path d="M4 10v4M8 6v12M12 9v6M16 4v16M20 10v4"/>'),
PDFs:ic("#ff453a",'<path d="M6 2h8l5 5v15H6Z"/><path d="M14 2v5h5M9 13h7M9 17h5"/>'),
Reminders:ic("#ff9500",'<path d="M6 10a6 6 0 0 1 12 0c0 6 2 7 2 7H4s2-1 2-7M10 21h4"/>'),
Locations:ic("#28a745",'<path d="M12 22s7-7 7-12a7 7 0 0 0-14 0c0 5 7 12 7 12Z"/><circle cx="12" cy="10" r="2.500"/>'),
Notes:ic("#e0a100",'<path d="M4 20h4L20 8l-4-4L4 16Z"/><path d="m13 7 4 4"/>'),
Videos:ic("#5856d6",'<rect x="2" y="5" width="20" height="14" rx="4"/><path d="m10 9 5 3-5 3Z"/>'),
Contacts:ic("#5b6470",'<circle cx="12" cy="8" r="4"/><path d="M4 21c1-5 4-7 8-7s7 2 8 7"/>')};
const art=k=>S.node({link:[k,"",""]}).querySelector("svg").outerHTML.replace("<svg",'<svg preserveAspectRatio="xMidYMid slice"');
const put=(sel,items)=>{document.querySelector(sel).innerHTML=items.map((h,i)=>`<span style="--a:${360/items.length*i+20}deg"><i><b class="dot">${h}</b></i></span>`).join("")};
put(".ring.in",[I.Links,art("ramen"),I["Voice notes"]]);put(".ring.out",[I.Reminders,art("apt"),I.PDFs,I.Notes,art("stretch"),I.Locations]);
const names=Object.keys(I),turn=[...names,...names];wheel.innerHTML=turn.map((n,i)=>`<div style="--a:${360/turn.length*i}deg"><b class="dot">${I[n]}</b>${n}</div>`).join("");
const F=[
["Save anything","Links, photos, files, stray thoughts. A tapback means it’s saved.",[{me:1,link:["ramen","Menya Kou, late-night ramen","instagram.com"],react:"👍"},{me:1,t:"gate code is 4417",react:"👍"}]],
["Find it in your own words","Half a memory is enough.",[{me:1,t:"that noodle spot for when dan visits?"},{t:"Menya Kou! from october"},{link:["ramen","Menya Kou, late-night ramen","instagram.com"]}]],
["Get reminded","Once, every Sunday, or the first of the month.",[{me:1,t:"remind me to call mom every sunday at 5"},{t:"got it, sundays at 5:00 pm PT"},{st:"Sunday 5:00 PM"},{t:"hey! time to call mom 📞"}]],
["Say it out loud","Send a voice note. Ask about it later.",[{me:1,voice:"0:14",react:"👍"},{st:"Thursday 8:12 AM"},{me:1,t:"what did the mechanic say?"},{t:"front brake pads, about $280, before march"}]],
["Tell it once","It remembers you, and how you like your replies.",[{me:1,t:"i’m vegetarian btw",react:"👍"},{me:1,t:"dinner spots i saved?"},{t:"1. Pico Taqueria\n2. Greenhouse"}]],
["See it all on one page","Ask for your page to browse and search every save.",[{me:1,t:"send me my page"},{t:"here’s your page"},{link:["page","Your satchel","textsatchel.com"]}]]];
const still=matchMedia("(prefers-reduced-motion: reduce)").matches,wait=ms=>new Promise(r=>setTimeout(r,ms));
F.forEach(([h,d,ms],i)=>{const a=document.createElement("article");a.innerHTML=`<div class="bx"><div class="chat"></div></div><h3>${h}</h3><p>${d}</p>`;live.append(a);const c=a.querySelector(".chat");
const all=()=>c.replaceChildren(...ms.map(m=>S.node({...m,tap:m.react})));all();if(still)return;
/* Each box loops its own chat while on screen, then rests on the finished state. */
let on=false,busy=false;const loop=async()=>{if(busy)return;busy=true;await wait(500+i%3*700);while(on){c.classList.add("off");await wait(200);c.replaceChildren();c.classList.remove("off");
for(const m of ms){if(!m.me&&!m.st&&!m.link){const t=S.node({typing:1});c.append(t);await wait(800);t.remove()}const n=S.node(m);c.append(n);if(m.react){await wait(600);S.react(n,m.react)}await wait(m.st?600:1000)}await wait(5200+i*250)}busy=false};
new IntersectionObserver(([e])=>{on=e.isIntersecting;if(on)loop()},{threshold:.5}).observe(a)})}
