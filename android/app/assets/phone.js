// Lets the PC's new tab page talk to the phone app. Runs before the page's own scripts.
(() => {
  let port = null;
  const waiting = [];
  window.ipc = { postMessage: (message) => (port ? port.postMessage(message) : waiting.push(message)) };
  // The app hands over a private line, addressed to this page only.
  addEventListener('message', (e) => {
    if (e.data !== 'aeronix' || !e.ports.length) return;
    port = e.ports[0];
    for (const message of waiting.splice(0)) port.postMessage(message);
  });
  const say = (message) => window.ipc.postMessage(JSON.stringify(message));

  addEventListener('DOMContentLoaded', () => {
    const q = document.getElementById('q');
    // Typing happens in the app's own address box, which has the suggestions.
    q.readOnly = true;
    q.removeAttribute('autofocus');
    document.getElementById('f').addEventListener('click', () => say({ cmd: 'type' }));

    const labels = document.querySelectorAll('.stats .stat span');
    labels[1].textContent = 'links made secure';
    labels[2].textContent = 'dangerous sites stopped';

    const icon = (body) => '<svg viewBox="0 0 24 24">' + body + '</svg>';
    const quick = document.createElement('div');
    quick.id = 'quick';
    quick.innerHTML = [
      ['private', 'Private', '<path d="M3 11h18M6 11l1.500-5.500a2 2 0 0 1 2.600-1.300L12 5l1.900-.8a2 2 0 0 1 2.600 1.300L18 11"/><circle cx="7.500" cy="16" r="2.500"/><circle cx="16.500" cy="16" r="2.500"/>'],
      ['bookmarks', 'Bookmarks', '<path d="M12 4l2.400 5 5.400.7-4 3.800 1 5.400L12 16.300 7.200 18.900l1-5.400-4-3.800 5.400-.7z"/>'],
      ['history', 'History', '<circle cx="12" cy="12" r="8"/><path d="M12 8v4.500l3 1.800"/>'],
      ['passwords', 'Passwords', '<circle cx="8" cy="15" r="4"/><path d="M11 12l8-8M16 7l3 3"/>'],
    ].map(([name, text, body]) => '<button data-quick="' + name + '">' + icon(body) + text + '</button>').join('');
    document.querySelector('.wrap').append(quick);
    quick.addEventListener('click', (e) => {
      const b = e.target.closest('[data-quick]');
      if (b) say({ cmd: 'quick', name: b.dataset.quick });
    });
  });
})();
