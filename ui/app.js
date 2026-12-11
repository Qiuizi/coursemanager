'use strict';
const $ = (id) => document.getElementById(id);
const bridge = window.__TAURI__;
const invoke = (cmd, args) => bridge ? bridge.core.invoke(cmd,args) : Promise.reject(new Error('请打开 Windows 桌面程序'));
const E = (v) => String(v ?? '').replace(/[&<>"']/g, ch => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[ch]));
const state = { data:{semesters:[],courses:[],tasks:[],materials:[]}, page:'dashboard', course:'', query:'', busy:false };
const current = () => state.data.courses.find(c => c.id === state.course);
const courseTitle = (id) => state.data.courses.find(c => c.id === id)?.name ?? '';
const modal = $('modal');
let runModal, toastTimer;
function tell(s,failed=false){
  clearTimeout(toastTimer);
  $('toast').textContent = s;
  $('toast').classList.toggle('error',failed);
  $('toast').hidden = false;
  toastTimer = setTimeout(() => $('toast').hidden = true, failed ? 8200 : 3800);
}
function today(){
  const d = new Date();
  return [d.getFullYear(),String(d.getMonth()+1).padStart(2,'0'),String(d.getDate()).padStart(2,'0')].join('-');
}
function size(n) {
  return n < 1024 ? n+' B' : n < 1048576 ? (n/1024).toFixed(0)+' KB' : (n/1048576).toFixed(1)+' MB';
}
const db = () => state.data;
const button = (name,id,css='button') => '<button type="button" class="'+css+'" data-action="'+id+'">'+name+'</button>';
async function refresh(){
  state.data=await invoke('snapshot');
  if(state.course && !current()) state.course='';
  render();
}
function nav(){
  $('tabs').querySelectorAll('[data-go]').forEach(b=>{
    if(!state.course && b.dataset.go===state.page) b.setAttribute('aria-current','page');
    else b.removeAttribute('aria-current');
  });
  $('courses').innerHTML=db().semesters.map(s=>{
    const courses=db().courses.filter(c=>c.semesterId===s.id);
    return '<div class="sem"><span>'+E(s.name)+'</span><button type="button" data-add-course="'+E(s.id)+'" class="icon-button" title="新建课程" aria-label="在 '+E(s.name)+' 新建课程">＋</button></div>'+
      courses.map(c=>'<button class="course" type="button" data-course="'+E(c.id)+'"'+(state.course===c.id?' aria-current="page"':'')+'><span class="course-label" title="'+E(c.name)+'">'+E(c.name)+'</span></button>').join('');
  }).join('');
  $('scope').textContent = current() ? (db().semesters.find(s => s.id===current().semesterId)?.name ?? '')+' / '+current().name : '课程工作台';
}
function matching(items,title){
  const q=state.query.trim().toLowerCase();
  return items.filter(x=>(!state.course||x.courseId===state.course) && (!q||[title(x),courseTitle(x.courseId),x.legacyLocation??''].join(' ').toLowerCase().includes(q)));
}
function materialRows(list) {
  return list.map(m=>{
    const extension=m.name.includes('.') ? m.name.split('.').at(-1).slice(0,6).toUpperCase() : 'FILE';
    return '<div class="row"><span class="file-icon" aria-hidden="true">'+E(extension)+'</span><div class="row-main"><strong>'+E(m.name)+'</strong>'+
      '<div class="meta">'+E(m.legacyLocation ? '旧资料库 / '+m.legacyLocation : courseTitle(m.courseId))+' &nbsp; '+E(size(m.bytes))+'</div></div>'+
      '<button type="button" class="light-link" data-locate="'+E(m.id)+'" aria-label="定位 '+E(m.name)+'">定位</button></div>';
  }).join('');
}
function taskRows(list) {
  return list.map(t=>{
    const late=t.due && t.due<today()&&!t.done;
    return '<div class="row'+(t.done?' done':'')+'"><input type="checkbox" data-task="'+E(t.id)+'" aria-label="完成 '+E(t.title)+'" '+(t.done?' checked':'')+'>'+
      '<div class="row-main"><strong>'+E(t.title)+'</strong><div class="meta">'+E(courseTitle(t.courseId))+'</div></div>'+
      (t.due?'<span class="badge'+(late?' late':'')+'">'+(late?'已逾期 · ':'')+E(t.due.slice(5))+'</span>':'')+'</div>';
  }).join('');
}
function panel(title, actions, content){
  return '<section class="panel"><div class="panel-head"><h2>'+title+'</h2>'+actions+'</div><div class="list">'+content+'</div></section>';
}
function blank(msg,action=''){return '<div class="empty"><span>'+msg+'</span>'+action+'</div>';}
function render(){
  nav();
  const displayRefresh=Boolean(db().legacyUnavailable || db().materials.some(m=>m.legacyLocation));
  if($('refresh-legacy')) $('refresh-legacy').hidden=!displayRefresh;
  const mats=matching(db().materials,m=>m.name).reverse();
  const tasks=matching(db().tasks,t=>t.title).sort((a,b)=>Number(a.done)-Number(b.done)||(a.due??'9999').localeCompare(b.due??'9999')||a.title.localeCompare(b.title));
  const scopeTasks=db().tasks.filter(x=>!state.course||x.courseId===state.course);
  const scopeMaterials=db().materials.filter(x=>!state.course||x.courseId===state.course);
  let title=current()?.name ?? ({dashboard:'课程工作台',materials:'资料',tasks:'待办'}[state.page]);
  let hint=current()?'':({dashboard:'按学期和课程收纳资料，安排下一项待办。',materials:'搜索已归入资料库的副本。',tasks:'按截止日期排列，复查已完成事项。'}[state.page]);
  const listMaterial=(cap)=>mats.length?materialRows(mats.slice(0,cap)):blank(state.query?'没有匹配的资料。':'还没有资料。可以将文件拖入窗口。',state.query?'':button('选择文件','pick'));
  const listTask=(cap)=>tasks.length?taskRows(tasks.slice(0,cap)):blank(state.query?'没有匹配的待办。':'还没有待办。',state.query?'':button('新建待办','task'));
  let out='<div class="intro"><div><h1>'+E(title)+'</h1></div>'+
    (db().courses.length && (state.course||state.page==='tasks')?button('＋ 待办','task'):'')+'</div>';
  if(!db().semesters.length && !state.query){
    out+='<section class="welcome"><h2>先建一个学期</h2><p>新增学期和课程，就可以收资料、记作业。也可以连接旧资料库。</p>'+button('新建学期','semester','primary')+'</section>';
  } else if(state.page==='dashboard' || state.course || state.query){
    out+='<div class="summary"><div class="metric"><span>'+(state.course?'课程资料':'课程')+'</span><strong>'+(state.course?scopeMaterials.length:db().courses.length)+'</strong></div>'+
    '<div class="metric"><span>待完成</span><strong>'+scopeTasks.filter(t=>!t.done).length+'</strong></div>'+
    '<div class="metric"><span>'+(state.course?'已完成':'已收资料')+'</span><strong>'+(state.course?scopeTasks.filter(t=>t.done).length:scopeMaterials.length)+'</strong></div></div>';
    const materialAction=state.course?'':button('查看全部','materials','light-link');
    out+='<div class="columns">'+panel('资料',materialAction,listMaterial(state.course||state.query?Infinity:6))+
      panel('待办',state.course?'':button('查看全部','tasks','light-link'),listTask(state.course||state.query?Infinity:6))+'</div>';
  } else if(state.page==='materials') out+=panel('全部资料','',listMaterial(Infinity));
  else out+=panel('全部待办','',listTask(Infinity));
  $('content').innerHTML=out;
}
function show(title,fields,label,action){
  if(modal.open && state.busy){tell('正在处理当前操作，请稍候。');return;}
  if(modal.open)modal.close();
  $('modal-title').textContent=title;
  $('fields').innerHTML=fields;
  $('confirm').textContent=label;
  $('confirm').disabled=false; $('modal-error').hidden=true;
  runModal=action;modal.showModal();
}
function modalError(e){$('modal-error').hidden=false;$('modal-error').textContent=e?.message ?? String(e);}
function closeModal(){if(!state.busy)modal.close();}
function semester(){
  show('新建学期','<label>名称 <input name="name" placeholder="如 2026 秋季" maxlength="72" required autofocus></label>','创建',async f=>{
    state.data=await invoke('change',{op:{kind:'semester',name:f.get('name')}}); render();tell('学期已创建');
  });
}
function addCourse(sid){
  show('新建课程','<label>课程名称 <input name="name" placeholder="如 数据结构" maxlength="72" required autofocus></label>','创建',async f=>{
    const before=new Set(db().courses.map(c=>c.id));
    state.data=await invoke('change',{op:{kind:'course',semesterId:sid,name:f.get('name')}});
    state.course=db().courses.find(c=>!before.has(c.id))?.id ?? '';
    state.page='dashboard';render();tell('课程已创建');
  });
}
function opts(selected=''){
  return '<option value="">选择课程</option>'+db().semesters.map(s=>'<optgroup label="'+E(s.name)+'">'+db().courses.filter(c=>c.semesterId===s.id).map(c=>
    '<option value="'+E(c.id)+'" '+(c.id===selected?' selected':'')+'>'+E(c.name)+'</option>').join('')+'</optgroup>').join('');
}
function addTask(){
  if(!db().courses.length){tell('请先建立课程。',true);return;}
  show('新建待办','<label>课程 <select name="course" required>'+opts(state.course)+'</select></label><label>待办事项 <input name="title" maxlength="72" required autofocus></label><label>截止日期（可选）<input type="date" name="due"></label>','保存',async f=>{
    state.data=await invoke('change',{op:{kind:'task',courseId:f.get('course'),title:f.get('title'),due:f.get('due')||null}});
    render();tell('待办已创建');
  });
}
function assign(draft){
  if(!db().courses.length){tell('请先建一门课程，再导入资料。',true);return;}
  show('归入课程 · '+draft.files.length+' 个文件',
    '<p class="note">只复制到资料库，不移动源文件。</p><label>批量设置课程 <select id="all-course">'+opts()+'</select></label>'+
    draft.files.map(f=>'<label class="assign"><span>'+E(f.name)+'<small>'+E(size(f.bytes))+'</small></span>'+
    '<select aria-label="'+E(f.name)+'的课程" name="i'+f.index+'" required>'+opts()+'</select></label>').join(''),'确认导入',async data=>{
      const assignments=draft.files.map(f=>({index:f.index,courseId:data.get('i'+f.index)}));
      const result=await invoke('import_files',{token:draft.token,assignments});
      await refresh();tell('已导入 '+result.copied+' 个文件'+(result.duplicates?'，跳过 '+result.duplicates+' 个相同副本':''));
    });
  $('all-course').addEventListener('change',e=>{if(e.target.value) $('fields').querySelectorAll('select[name]').forEach(x=>x.value=e.target.value);});
}
async function pick(){
  if(!db().courses.length){tell('请先建一门课程，再导入资料。',true);return;}
  const draft=await invoke('choose_files');if(draft)assign(draft);
}
async function legacy(){
  const draft=await invoke('choose_legacy');
  if(!draft)return;
  const info=draft.preview;
  if(!info.semesters.length){tell('旧工作区没有可导入的学期。');return;}
  const rows=info.semesters.map(s=>'<li><strong>'+E(s.name)+'</strong> · '+s.courses.length+' 门课<br><span class="note">'+E(s.courses.join('、'))+'</span></li>').join('');
  show('连接旧资料库','<p class="note">找到 '+info.files+' 个课程资料。仅在原位置建立只读索引，不搬动文件。'+(info.skipped?' 已忽略 '+info.skipped+' 个隐藏、内部或链接条目。':'')+'</p><ul>'+rows+'</ul>','连接资料库',async()=>{
    const result=await invoke('import_legacy',{token:draft.token});
    await refresh();tell('已连接 '+result.files+' 个旧资料');
  });
}
function go(page,course=''){state.page=page;state.course=course;state.query='';$('search').value='';render();}
function check(promise){promise.catch(e=>tell(e?.message??String(e),true));}
$('new-sem').onclick=semester;
$('pick').onclick=()=>check(pick());
$('legacy').onclick=()=>check(legacy());
if($('refresh-legacy')) $('refresh-legacy').onclick=()=>check(invoke('refresh_legacy').then(data=>{state.data=data;render();tell('旧资料已刷新');}));
$('locate-home').onclick=()=>check(invoke('locate_home'));
$('search').addEventListener('input',e=>{state.query=e.target.value;render();});
$('tabs').onclick=e=>{const b=e.target.closest('[data-go]');if(b)go(b.dataset.go);};
$('courses').onclick=e=>{
  const add=e.target.closest('[data-add-course]'), select=e.target.closest('[data-course]');
  if(add)addCourse(add.dataset.addCourse);else if(select)go('dashboard',select.dataset.course);
};
$('content').onclick=e=>{
  const b=e.target.closest('[data-action]'), p=e.target.closest('[data-locate]');
  if(p){check(invoke('locate_asset',{id:p.dataset.locate}));return;}
  if(!b)return;
  switch(b.dataset.action){
    case 'semester':semester();break;
    case 'pick':check(pick());break;
    case 'task':addTask();break;
    default:go(b.dataset.action);
  }
};
$('content').onchange=e=>{
  const id=e.target.dataset.task;if(!id)return;
  const done=e.target.checked;
  e.target.disabled=true;
  check(invoke('change',{op:{kind:'done',id,done}}).then(d=>{state.data=d;render();},err=>{render();throw err;}));
};
$('cancel').onclick=closeModal;$('close').onclick=closeModal;
modal.addEventListener('cancel',e=>{if(state.busy)e.preventDefault();});
$('modal-form').onsubmit=async e=>{
  e.preventDefault(); if(!runModal||state.busy)return;
  state.busy=true; $('confirm').disabled=true;$('modal-error').hidden=true;
  try {await runModal(new FormData(e.currentTarget));modal.close();}
  catch(error){modalError(error);}
  finally{state.busy=false;$('confirm').disabled=false;}
};
if(bridge){
  check(bridge.event.listen('coursemanager-files',e=>assign(e.payload)));
  check(bridge.event.listen('coursemanager-error',e=>tell(e.payload,true)));
  check(refresh().then(()=>{if(db().legacyUnavailable)tell('旧资料库暂不可用。请确认目录还在，再重新连接。',true);}));
}else{render();tell('这是界面预览。文件和持久化请在 CourseManager.exe 中使用。');}
