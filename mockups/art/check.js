// Runs the mock-up's logic without a browser: every {{hole}} must resolve, and the main flows must work.
const fs=require('fs'),s=fs.readFileSync(__dirname+'/../project/Main.dc.html','utf8');
const js=s.match(/<script type="text\/x-dc"[^>]*>([\s\S]*?)<\/script>/)[1], html=s.split('</x-dc>')[0];
global.window={scrollTo(){}};
class DCLogic{constructor(p){this.props=p||{}}setState(x){this.state={...this.state,...x}}}
const C=new Function('DCLogic',js+';return Component')(DCLogic);
const loops={};for(const m of html.matchAll(/<sc-for list="{{([\w.]+)}}" as="(\w+)"/g))(loops[m[2]]??=[]).push(m[1]);
const get=(o,p)=>p.split('.').reduce((a,k)=>a?.[k],o);
const items=(v,x)=>{const[h,...r]=x.split('.');const a=loops[h]&&r.length?loops[h].flatMap(y=>items(v,y)).flatMap(i=>get(i,r.join('.'))??[]):get(v,x);if(!Array.isArray(a))throw 'not a list: '+x;return a};
function holes(c,l){const v=c.renderVals();for(const m of html.matchAll(/{{\s*([\w.]+)\s*}}/g)){const p=m[1];if(p==='true'||p==='false')continue;const[h,...r]=p.split('.');
 if(loops[h]){const ok=loops[h].some(x=>{const a=items(v,x);return !a.length||a.every(i=>(r.length?get(i,r.join('.')):i)!==undefined)});if(!ok)throw l+': '+p}
 else if(get(v,p)===undefined)throw l+': '+p}return v}
const is=(a,b,l)=>{if(a!==b)throw `${l}: got ${a}, wanted ${b}`};
let c=new C({}),v=holes(c,'search');is(v.results.length,8,'all');
v.gameChips[0].pick();v=holes(c,'game');console.log('Stardew:',v.results.map(r=>r.name).join());
c.renderVals().setDist({target:{value:'100'}});is(c.renderVals().results.length,1,'near');c.renderVals().setQ({target:{value:'zzz'}});is(holes(c,'none').noResults,true,'none');
c.renderVals().clearFilters();c.view('maya');v=holes(c,'profile');v.thumbs[2].pick();c.renderVals().askPhoto();v=holes(c,'ask');is(v.outgoing,true,'outgoing');is(!!v.quote,true,'quote');is(v.chat.name,'Maya','chat');
v.setDraft({target:{value:'hi'}});c.renderVals().send();v=holes(c,'sent');is(v.msgs.length,1,'sent');is(v.draft,'','cleared');
v.tabs[1].pick();v=c.renderVals();is(v.rows.length,2,'requests');v.rows[0].pick();v=holes(c,'request');is(v.isRequest,true,'request');v.setDraft({target:{value:'yo'}});c.renderVals().send();is(c.renderVals().isRequest,false,'accepted');
c.renderVals().blockChatter();v=holes(c,'block');is(v.noThread,true,'closed');is(v.results.length,7,'hidden');v.undoBlock();is(c.renderVals().results.length,8,'undo');
c.renderVals().setShow({target:{value:'Woman'}});is(c.renderVals().results.length,4,'women');c.renderVals().clearFilters();c.renderVals().setQ({target:{value:'hiking'}});is(c.renderVals().results.map(r=>r.name).join(),'Maya,June','hobby');
const ev=value=>({target:{value}});
c=new C({start:'signup'});v=holes(c,'signup');is(v.signedIn,false,'signed out');v.submitAuth();is(!!c.renderVals().authErr,true,'needs name');
c.renderVals().setAcctName(ev('Sam'));c.renderVals().setAcctEmail(ev('sam@example.com'));c.renderVals().setAcctPass(ev('longenough'));c.renderVals().setAcctBirth(ev((new Date().getFullYear()-17)+'-01-01'));c.renderVals().submitAuth();is(c.renderVals().authErr,'You need to be 18 or older to join.','minor');
c.renderVals().setAcctBirth(ev('1995-06-01'));c.renderVals().submitAuth();v=holes(c,'sent');is(v.isSent,true,'sent');v.openLink();v=holes(c,'set up');is(v.isEdit,true,'edit');v.save();is(c.renderVals().saveNote,'Add your city so people can find you.','city');
v.preview();v=holes(c,'empty preview');is(v.isMe,true,'me');is(v.noPhoto,true,'no photo');is(v.who.age>=31,true,'age');v.goBack();
c.renderVals().setPlace(ev('Austin, TX'));c.renderVals().myGoals[0].pick();c.renderVals().myInterest[0].pick();c.renderVals().setGameQ(ev('My Odd Game'));v=c.renderVals();is(v.gamePicks[0].label,'Add "My Odd Game"','custom');v.gamePicks[0].pick();
for(let i=0;i<6;i++)c.renderVals().gamePicks[0]?.pick();v=holes(c,'full shelf');is(v.ed.games.length,5,'max 5 games');for(const k of [1,2,3]){c.renderVals().kindChips[k].pick();for(let i=0;i<5;i++)c.renderVals().gamePicks[0].pick()}v=holes(c,'all shelves');is([v.ed.movies,v.ed.shows,v.ed.books].map(x=>x.length).join(),'3,3,3','3 each');v.save();v=holes(c,'live');is(v.isSearch,true,'search');is(v.show,'Woman','filter from interest');
c=new C({start:'edit'});v=holes(c,'edit');v.myShelves[0].spines[0].pick();v=c.renderVals();is(v.ed.games.length,3,'removed');is(v.saveNote,'You have unsaved changes.','dirty');is(v.themeCards.length,51,'themes');v.themeCards[13].pick();is(c.renderVals().edT.name,v.themeCards[13].name,'theme');c.renderVals().modeChips[1].pick();is(holes(c,'light').themeCards.every(t=>t.mode==='Light'),true,'light only');v.tiles[1].main();is(c.renderVals().tiles[0].src,v.tiles[1].src,'main photo');c.renderVals().save();is(c.renderVals().toastText,'Profile saved.','saved');
c=new C({start:'signup',phone:true});c.renderVals().switchAuth();v=holes(c,'login');is(v.isLogin,true,'login');v.forgot();holes(c,'forgot');
c=new C({phone:true,start:'chat'});v=holes(c,'phone list');is(v.showThread,false,'list');v.rows[0].pick();is(c.renderVals().showList,false,'thread');c.renderVals().closeThread();is(c.renderVals().showList,true,'back');
const t={};for(const m of html.matchAll(/<(\/?)(div|span|button|sc-if|sc-for|section|main|header|nav|label|select|dl|dt|dd|p|h1|h2|svg|form|textarea|aside|b)\b[^>]*?>/g))t[m[2]]=(t[m[2]]||0)+(m[1]?-1:1);
for(const k in t)is(t[k],0,'unclosed '+k);console.log('ok');process.exit(0)
