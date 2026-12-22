(() => {
  const duration = 25 * 60 * 1000;
  const key = 'probro-focus-end-v1';
  const clock = document.getElementById('clock');
  const notice = document.getElementById('notice');
  const begin = document.getElementById('begin');
  let end = 0;
  try { end = Number(localStorage.getItem(key)) || 0; } catch {}
  function save() {
    try { localStorage.setItem(key, String(end)); } catch {}
  }
  function paint() {
    const seconds = Math.ceil(Math.min(duration, Math.max(0, end ? end - Date.now() : duration)) / 1000);
    const display = [Math.floor(seconds / 60), seconds % 60].map(n => String(n).padStart(2,'0')).join(':');
    if (clock.textContent !== display) clock.textContent = display;
    begin.disabled = Boolean(end && seconds);
    if (end && !seconds) notice.textContent = 'Focus session complete.';
  }
  begin.addEventListener('click', () => { end = Date.now() + duration; notice.textContent = 'Focus session started.'; save(); paint(); });
  document.getElementById('reset').addEventListener('click', () => { end = 0; notice.textContent = 'Timer reset.'; save(); paint(); });
  window.addEventListener('storage', e => { if (e.key === key) { end = Number(e.newValue) || 0; notice.textContent = ''; paint(); } });
  setInterval(paint, 250);
  paint();
})();
