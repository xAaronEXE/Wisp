const test = require('node:test');
const assert = require('node:assert/strict');
const {providerFor, observe} = require('./worker.js');
const {key} = require('./manifest.json');
test('extension key identifies the host allowlist entry',()=>{
  const id = require('crypto').createHash('sha256').update(Buffer.from(key,'base64')).digest('hex').slice(0,32).replace(/./g,x=>String.fromCharCode(97+parseInt(x,16)));
  assert.equal(id,'ghjemdaipmdebelhbjfjlpkhpdoaefij');
});
test('rejects lookalikes, chats and billing',()=>{
  for(const url of ['https://claude.ai.example/settings/usage','https://claude.ai/chat/test','http://grok.com/dashboard','https://grok.com/dashboard/billing']) assert.equal(providerFor(url),undefined);
});
function sample(url,innerText,dialog=true) {
  global.location = new URL(url);
  const node = {innerText,getClientRects:()=>[{}]};
  global.document = {body:node, querySelector:()=>null,querySelectorAll:()=>dialog?[node]:[]};
  let reply;
  global.chrome = {runtime:{sendMessage: async msg => {reply=msg;}}};
  observe(providerFor(url),url);
  global.stopWisp?.();
  return reply;
}
test('Claude session and weekly readings exclude extra usage',()=>{
  assert.deepEqual(sample('https://claude.ai/settings/usage','Current session\nResets in 2 hr\n0% used\nWeekly limits\nAll models\n28% used\nExtra usage\n95% used'),{provider:'claude',data:{session:0,weekly:28}});
});
test('Gemini requires a usage panel and converts remaining to used',()=>{
  const url = 'https://gemini.google.com/app';
  assert.equal(sample(url,'Messages\n50% used',false),undefined);
  assert.deepEqual(sample(url,'Usage limits\n82% remaining'),{provider:'gemini',data:{overall:18}});
});
test('Grok accepts a weekly meter but skips top-ups and invalid readings',()=>{
  assert.deepEqual(sample('https://grok.com/dashboard','Weekly usage\n45%\nAdditional usage\n80% used'),{provider:'grok',data:{weekly:45}});
  assert.equal(sample('https://grok.com/dashboard','Weekly usage\n120% used'),undefined);
});
