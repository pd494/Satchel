const $ = selector => document.querySelector(selector)
const ramen = ['ramen','Menya Kou, late-night ramen','instagram.com']
const gate = 'gate code is 4417'
const flowers = 'mia likes peonies, not roses'
const link = data => S.node({link:data}).querySelector('.card').innerHTML
const note = (t,time) => S.node({me:true,t}).outerHTML + '<small>Note · '+time+'</small>'
const saves = [
  ['Links',link(ramen)],
  ['Notes',note(gate,'5h ago')],
  ['Reminders','<div>🔔 &nbsp; call mom<br><span>Sat, Dec 26, 5:32 AM</span></div>'],
  ['Links',link(['apt','2BR with balcony','maplecourtapts.com'])],
  ['Voice notes','<div><span class="play">▶</span>“front brake pads, about $280, before march”</div>'],
  ['Files','<div>lease.pdf<small>File</small></div>'],
  ['Locations','<div class="map"></div><div>Dolores Park</div>'],
  ['Links',link(['stretch','10 min hip flexor routine','youtube.com'])],
  ['Contacts','<div>Jess Park<small>Contact</small></div>']
]
const newest = ['Notes',note(flowers,'Just now')]
const filter = $('select'), search = $('.tools input'), thread = $('#thread')
for(const type of new Set(saves.map(item=>item[0]))) filter.add(new Option(type))
$('#privacy').onclick = ()=>S.toast('Your page is private unless you make it public.')
$('footer').append($('.join').cloneNode(true))
const mobile = matchMedia('(max-width:700px)')
const reduced = matchMedia('(prefers-reduced-motion:reduce)')
let saved = false
function render(animate=false){
  const items = saved ? [newest,...saves] : saves
  $('#count').textContent = items.length+' saved'
  const columns = Array.from({length:mobile.matches?2:3},()=>{
    const el = document.createElement('div')
    el.className = 'column'
    return el
  })
  $('#cards').replaceChildren(...columns)
  for(const item of items){
    const [type,html] = item
    if(filter.value!=='All' && filter.value!==type) continue
    const el = document.createElement('div')
    el.className = 'tile'+(type==='Notes'?' chat note':type==='Reminders'?' reminder':'')
    el.innerHTML = html
    if(!el.textContent.toLowerCase().includes(search.value.trim().toLowerCase())) continue
    if(animate && item===newest) el.classList.add('rise')
    columns.reduce((a,b)=>a.offsetHeight<=b.offsetHeight?a:b).append(el)
  }
  if(!$('.tile')) $('#cards').textContent='No matching saves'
}
search.oninput = filter.onchange = ()=>render()
function fit(){
  $('.flow').style.zoom = Math.min(1,($('#demo').clientWidth-18)/(mobile.matches?754:1100))
  render()
}
new ResizeObserver(fit).observe($('main'))
mobile.onchange = fit
let timers = []
function demo(){
  timers.forEach(clearTimeout)
  saved = false
  search.value=''
  filter.selectedIndex=0
  $('.page').scrollTop=0
  thread.replaceChildren(S.node({me:true,t:gate,tap:'👍'}),S.node({me:true,link:ramen,tap:'👍'}),S.node({st:'Today 9:41 AM'}))
  const message = S.node({me:true,t:flowers})
  function send(){
    message.classList.add('rise')
    thread.append(message)
  }
  function save(){
    saved=true
    render(true)
    S.react(message,'👍')
  }
  if(reduced.matches){send();save();return}
  render()
  timers=[setTimeout(send,850),setTimeout(save,1180)]
}
$('#replay').onclick = reduced.onchange = demo
fit()
demo()

const examples = [
  ['#e0efff','Save with a text','Send links, photos, videos, PDFs, contacts, locations or notes. A 👍 means it’s saved.',[{me:true,link:ramen,tap:'👍'},{me:true,t:gate,tap:'👍'}]],
  ['#e6f6e7','Find it in your own words','Even half a memory is enough.',[{me:true,t:'that noodle spot for when dan visits?'},{t:'Menya Kou! You saved it in October.'},{link:ramen}]],
  ['#fff0db','Get a text when it’s time','Set a reminder once or have it repeat.',[{me:true,t:'remind me to call mom every sunday at 5'},{t:'Got it, Sundays at 5 pm.'},{st:'Sunday 5:00 PM'},{t:'Time to call mom 📞'}]],
  ['#efe9ff','Ask about a voice note','Satchel transcribes it so you can ask about it later.',[{me:true,voice:'0:14',tap:'👍'},{st:'Thursday 8:12 AM'},{me:true,t:'what did the mechanic say?'},{t:'Front brake pads, about $280, before March.'}]],
  ['#ffe7ed','Tell it once','Satchel remembers your preferences, right down to how short you like replies.',[{me:true,t:'i’m vegetarian. keep replies short please',tap:'👍'},{me:true,t:'dinner spots i saved?'},{t:'1. Pico Taqueria\n2. Greenhouse'}]],
  ['#e4f5f7','Browse every save','Search or filter your page. It stays private unless you make it public.',[{me:true,t:'send me my page'},{t:'Here’s your page'},{link:['page','Your satchel','textsatchel.com']}]]
]
const observer = new IntersectionObserver(entries=>{
  for(const {target,isIntersecting} of entries){
    if(!isIntersecting) continue
    observer.unobserve(target)
    if(!reduced.matches) target.querySelectorAll('.m').forEach((node,i)=>{
      node.style.animation='card-rise 300ms var(--out) '+i*160+'ms both'
    })
  }
},{threshold:.25})
for(const [tone,title,copy,messages] of examples){
  const article=document.createElement('article')
  article.style.setProperty('--tone',tone)
  article.innerHTML='<div class="chat"></div><h3>'+title+'</h3><p>'+copy+'</p>'
  article.firstChild.append(...messages.map(S.node))
  $('#features').append(article)
  observer.observe(article.firstChild)
}
