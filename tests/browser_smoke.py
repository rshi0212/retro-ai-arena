"""Exercise the exported spectator with real Chrome in the CI runner."""

from html import escape
from pathlib import Path
import re
import subprocess
import sys
import tempfile

# The page under test has no external assets. Isolate viewports in srcdoc
# frames so Chrome's minimum outer window size cannot mask phone overflow.
checks = """
(async function () {
  const check = (ok, label) => {if (!ok) throw Error(label)};
  try {
    for (const width of [1440, 900, 721, 540, 390, 360, 320]) {
      const frame = document.createElement('iframe');
      frame.width = width;
      frame.height = 1600;
      frame.srcdoc = document.querySelector('textarea').value;
      const loaded = new Promise(resolve => frame.onload = resolve);
      document.body.appendChild(frame);
      await loaded;
      const doc = frame.contentDocument;
      const get = id => doc.getElementById(id);
      check(doc.documentElement.scrollWidth <= width, 'overflow ' + width);
      if (doc.getElementById('matrix')) {
        check(get('rows').rows.length === 3, 'standings');
        check(get('status').textContent.includes('第 6 帧'), 'fastest route');
        get('races').children[1].click();
        get('matrix').querySelectorAll('button')[4].click();
        check(get('detail').textContent.includes('0x008C'), 'selected memory change');
        check(get('detail').textContent.includes('↑'), 'effective key');
        get('rows').querySelectorAll('button')[1].click();
        check(get('status').textContent === '本局未达标', 'idle result');
        check(doc.documentElement.scrollWidth <= width, 'table overflow ' + width);
        frame.remove();
        continue;
      }
      check(doc.querySelector('.pad').scrollWidth <= doc.querySelector('.pad').clientWidth + 1,
            'pad overflow ' + width);
      check(get('picture').naturalWidth === 256, 'missing frame');
      check(get('status').textContent === '离线回放 · 已复核', 'status');
      check(get('result').textContent === '第 14 帧', 'verdict');
      check(get('track').children.length === 16, 'frame count');
      get('track').children[7].click();
      check(get('buttons').textContent === '←', 'frame eight');
      get('next').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}));
      check(get('mask').textContent === '0x80', 'right key');
      check(get('changes').rows.length === 2, 'RAM delta');
      get('prev').click();
      check(get('counter').textContent === '08 / 16', 'reverse');
      get('next').click();
      get('play').click();
      check(get('play').textContent.includes('暂停'), 'play');
      get('play').click();
      check(get('play').textContent.includes('播放'), 'pause');
      frame.remove();
    }
    document.body.setAttribute('data-test', 'ok');
  } catch (err) {
    document.body.setAttribute('data-test', String(err));
  }
})();
"""
with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    harness = tmp / "harness.html"
    content = escape(Path(sys.argv[1]).read_text(), quote=False)
    harness.write_text('<!doctype html><meta charset="utf-8"><body><textarea hidden>'
                       + content + '</textarea><script>' + checks + '</script>')
    proc = subprocess.run(["google-chrome", "--headless", "--disable-gpu",
                           "--disable-background-networking", "--no-first-run",
                           "--user-data-dir=" + str(tmp / "profile"),
                           "--virtual-time-budget=8000", "--dump-dom", harness.as_uri()],
                          capture_output=True, text=True, timeout=25)
    state = re.search(r'<body data-test="([^"]+)"', proc.stdout)
    assert state and state[1] == "ok", (state[1] if state else proc.stderr[-1100:])
    if len(sys.argv) > 2:
        print("League UI passed: seven viewports, group results, round selection and RAM changes")
    else:
        print("Chrome passed: 7 viewports, actual PNG, frame seeking, keyboard, play and pause")
