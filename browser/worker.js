// Only an explicit toolbar click grants access. Never request cookies, history or broad host permissions.
function providerFor(url) {
  const {origin, pathname} = new URL(url);
  if (origin === 'https://claude.ai' && /^\/settings\/usage\/?$/.test(pathname)) return 'claude';
  if (origin === 'https://grok.com' && /^\/dashboard(?:\/usage)?\/?$/.test(pathname)) return 'grok';
  if (origin === 'https://gemini.google.com') return 'gemini';
}

// Runs in an isolated world. Only percentages leave this function.
function observe(provider, url) {
  if (location.href !== url) return false;
  const root = () => {
    if (provider !== 'gemini') return document.querySelector('main') || document.body;
    const scopes = document.querySelectorAll('dialog[open], [role="dialog"], [role="tabpanel"], mat-dialog-container, [aria-label="Usage"]');
    for (const el of scopes) {
      if (el.getClientRects().length && /\b(usage|limits)\b/i.test(el.innerText.slice(0, 150))) return el;
    }
    if (/(?:^|\/)usage\/?$/.test(location.pathname)) return document.querySelector('main');
  };
  if (!root()) return false;
  globalThis.stopWisp?.();
  let previous = '', last = 0;
  const sample = () => {
    if (location.href !== url) return globalThis.stopWisp();
    const panel = root();
    if (!panel) return;
    const text = panel.innerText.slice(0, 8000);
    const data = {};
    let slot;
    for (const line of text.split(/\n/)) {
      if (/extra usage|additional usage|top.up|spending cap|billing history|usage breakdown/i.test(line)) break;
      if (/\b(weekly|this week|all models|7.day)\b/i.test(line)) slot = 'weekly';
      else if (/current session|5.hour|five.hour|session limit/i.test(line)) slot = 'session';
      else if (/sonnet only|opus only|other models/i.test(line)) slot = undefined;
      const m = line.match(/(?:^|\s)(\d{1,3}(?:\.\d+)?)\s*%\s*(used|consumed|remaining|left|available)?/i);
      if (!m || Number(m[1]) > 100 || /discount|save |off\b|increase|decrease/i.test(line)) continue;
      if (!slot && !m[2]) continue;
      const used = /remaining|left|available/i.test(m[2]) ? 100 - Number(m[1]) : Number(m[1]);
      const key = slot || (provider === 'grok' ? 'weekly' : 'overall');
      if (data[key] === undefined) data[key] = used;
      slot = undefined;
    }
    if (Object.keys(data).length === 0) return;
    const signature = JSON.stringify(data);
    if (previous === signature || Date.now() - last < 2000) return;
    previous = signature;
    last = Date.now();
    chrome.runtime.sendMessage({provider, data}).catch(() => globalThis.stopWisp());
  };
  const timer = setInterval(sample, 2500);
  globalThis.stopWisp = () => clearInterval(timer);
  sample();
  return true;
}

if (typeof module !== 'undefined') module.exports = {providerFor, observe};
else {
  const host = 'com.wispdesktop.usage';
  const key = id => 'tab' + id;
  const saved = async id => (await chrome.storage.session.get(key(id)))[key(id)];
  const badge = (tabId, text, title) => Promise.all([
    chrome.action.setBadgeText({tabId, text}), chrome.action.setTitle({tabId, title})
  ]);
  async function stop(id) {
    await chrome.storage.session.remove(key(id));
    await chrome.alarms.clear(key(id));
    await chrome.scripting.executeScript({target:{tabId:id}, func:() => globalThis.stopWisp?.()}).catch(()=>{});
    await badge(id, '', 'Stopped sharing. Click to reconnect.').catch(()=>{});
  }
  async function attach(id, cfg) {
    await badge(id, '…', 'Waiting for a visible usage percentage. Click to stop.');
    const [result] = await chrome.scripting.executeScript({
      target:{tabId:id}, func:observe, args:[cfg.provider, cfg.url]
    });
    if (!result.result) {
      await stop(id);
      await badge(id, '?', 'Open Settings → Usage and click Wisp again.');
    }
  }
  chrome.action.onClicked.addListener(async tab => {
    if (await saved(tab.id)) return stop(tab.id);
    const provider = providerFor(tab.url || 'about:blank');
    if (!provider) return badge(tab.id, '?', 'Open Claude Settings → Usage, Gemini Settings → Usage or the Grok dashboard.');
    const cfg = {provider, url:tab.url};
    await chrome.storage.session.set({[key(tab.id)]:cfg});
    // A dedicated, inactive usage tab can refresh independently of the desktop client.
    if (provider !== 'gemini') chrome.alarms.create(key(tab.id), {periodInMinutes:2});
    await attach(tab.id, cfg).catch(() => stop(tab.id));
  });
  chrome.runtime.onMessage.addListener(async (message, sender) => {
    const id = sender.tab?.id;
    if (!id || sender.frameId !== 0) return;
    const cfg = await saved(id);
    if (!cfg || cfg.url !== sender.url || cfg.provider !== message.provider || providerFor(sender.url) !== cfg.provider) return;
    try {
      const reply = await chrome.runtime.sendNativeMessage(host, message);
      if (!reply?.ok) throw Error();
      await badge(id, 'ON', 'Sent to Wisp. Click to stop sharing.');
    } catch {
      await badge(id, '!', 'Open Wisp → AI limits → Set up, then reconnect.');
    }
  });
  chrome.tabs.onUpdated.addListener(async (id, change, tab) => {
    if (!change.url && change.status !== 'complete') return;
    const cfg = await saved(id);
    if (!cfg) return;
    if (tab.url !== cfg.url) return stop(id);
    if (change.status === 'complete') await attach(id, cfg).catch(()=>stop(id));
  });
  chrome.tabs.onRemoved.addListener(id => {
    chrome.storage.session.remove(key(id));
    chrome.alarms.clear(key(id));
  });
  chrome.alarms.onAlarm.addListener(async alarm => {
    const id = Number(alarm.name.slice(3));
    const cfg = await saved(id);
    const tab = await chrome.tabs.get(id).catch(()=>null);
    if (!cfg || !tab || tab.url !== cfg.url) return stop(id);
    if (!tab.active && !tab.discarded && tab.status === 'complete' && cfg.provider !== 'gemini') {
      await chrome.scripting.executeScript({target:{tabId:id}, func:url=>{
        if (location.href === url && document.hidden && !document.querySelector('input:focus,textarea:focus,[contenteditable=true]:focus')) location.reload();
      },args:[cfg.url]}).catch(()=>stop(id));
    }
  });
}
