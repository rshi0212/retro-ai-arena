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
      if (get('detour-data-v1')) {
        const select=(id,v)=>{get(id).value=v;get(id).dispatchEvent(new Event('change'))};
        const view=()=>get('screen').toDataURL();
        const finish=()=>{get('step').value=get('step').max;get('step').dispatchEvent(new Event('input'))};
        const first=view();
        check(get('case').length===64 && get('step').value==='13' && first.length>1000,'Detour starts');
        check(get('stat').textContent==='32/32' && get('inspect').length===5,'Detour totals');
        select('inspect','14');
        check(get('evidence').querySelectorAll('tbody tr').length===23 && get('state').textContent.includes('回退'),'Detour dead end');
        check(doc.documentElement.scrollWidth<=width && get('evidence').scrollWidth<=get('evidence').clientWidth,'Detour overflow');
        get('next').click();check(view()!==first,'Detour advance');
        get('prev').click();check(view()===first,'Detour back');
        get('play').click();check(get('play').textContent==='暂停','Detour play');
        select('policy','Nudge');finish();
        check(get('move').textContent==='撞毁' && get('stat').textContent==='8/32','Nudge crash');
        select('case','-16');check(get('stat').textContent==='13/32','Nudge regression');
        select('policy','Retry');check(get('stat').textContent==='23/32','Retry');
        get('jump').click();check(view()===first && get('play').textContent==='播放','Detour double rewind');
        finish();check(get('move').textContent.includes('飞满'),'Detour finish');
        get('hanoi').click();
        check(get('case').length===8 && get('stat').textContent==='502 步','Hanoi campaign');
        check(get('note').textContent.includes('显示不全') && get('evidence').querySelectorAll('b').length===8,'Hanoi clipped');
        get('jump').click();check(get('move').textContent==='八关全通' && get('next').disabled,'Hanoi win');
        get('cases').children[0].click();check(get('step').max==='2' && get('prev').disabled,'Hanoi first');
        get('shooter').click();check(get('case').length===32 && get('stat').textContent==='1,403 帧','Combo totals');
        get('jump').click();check(get('move').textContent.includes('A') && get('step').value==='39','Combo timing');
        finish();check(get('move').textContent==='已看到火箭','Combo shot');
        select('policy','Serial');check(get('stat').textContent==='2,249 帧','Serial');
        get('reset').click();get('study').open=true;
        check(doc.documentElement.scrollWidth<=width && get('source').href.includes('Space-Shooter'),'Detour source');
        get('galaxy').click();check(view()===first,'Detour switch back');
        frame.remove();continue;
      }
      if (get('vigil-data-v1')) {
        const select=(id,v)=>{get(id).value=v;get(id).dispatchEvent(new Event('change'))};
        const view=()=>get('left').toDataURL();
        const finish=()=>{get('step').value=get('step').max;get('step').dispatchEvent(new Event('input'))};
        const first=view();
        check(get('case').length===34 && get('step').value==='60' && first.length>1000,'Vigil starts');
        check(get('wins').textContent==='32/32' && get('delta').textContent==='-25.5%','Vigil totals');
        check(get('probes').rows.length===10 && get('crops').querySelectorAll('canvas').length===3,'Vigil crops');
        get('probes').querySelector('button').click();
        check(get('crops').querySelectorAll('canvas').length===1 && get('detail').textContent.includes('提前停止'),'Vigil rejection');
        get('next').click();check(view()!==first,'Vigil advance');
        get('prev').click();check(view()===first,'Vigil back');
        get('play').click();check(get('play').textContent==='暂停','Vigil play');
        get('turn').click();check(get('play').textContent==='播放' && get('step').value==='62','Vigil seek');
        check(get('probes').rows.length===12 && doc.documentElement.scrollWidth<=width,'Vigil full menu');
        finish();
        check(get('left-state').textContent==='三圈夺冠' && get('right-state').textContent==='血量耗尽','Vigil verdict');
        select('case','143');select('policy','Pace');finish();
        check(get('right-state').textContent==='血量耗尽' && get('left-state').textContent==='三圈夺冠','Vigil regression');
        get('galaxy').click();
        check(get('case').length===32 && get('wins').textContent==='13/32' && get('step').value==='45','Vigil flight');
        check(get('scores').rows.length===4 && get('crops').querySelectorAll('canvas').length===4,'Vigil challenge');
        get('probes').querySelector('button').click();
        check(get('detail').textContent.includes('状态异常') && get('crops').textContent.includes('y=169'),'Vigil stopped ship');
        check(doc.documentElement.scrollWidth<=width,'Vigil flight overflow');
        finish();check(get('left-state').textContent==='跑满' && get('right-state').textContent==='状态异常','Vigil state 64');
        select('lead','Vigil');check(get('wins').textContent==='4/32' && get('response').hidden,'Vigil no challenge');
        select('policy','Idle');get('cases').children[0].click();finish();
        check(get('right-state').textContent==='撞毁' && get('case').value==='-16','Vigil idle');
        get('reset').click();check(get('prev').disabled,'Vigil reset');
        get('study').open=true;
        check(doc.documentElement.scrollWidth<=width && get('source').href.includes('NES_GalaxyPatrol'),'Vigil study');
        get('race').click();check(view()===first && get('source').href.includes('nes-race-danmaku'),'Vigil switch back');
        frame.remove();continue;
      }
      if (get('pace-data-v1')) {
        const pick=(id,v)=>{get(id).value=v;get(id).dispatchEvent(new Event('change'))};
        const view=id=>get(id).toDataURL();
        const first=view('left');
        check(get('delay').length===40 && get('policy').length===3,'Pace pairs');
        check(get('wins').textContent==='30/32' && get('board').rows.length===4,'Pace results');
        check(get('cost').textContent==='275,904' && get('delta').textContent==='+14','Pace totals');
        check(first.length>1000 && get('step').value==='9','Pace sample');
        check(get('trials').children.length===3 && get('choice').textContent==='左12 右36','Pace trial');
        check(get('trials').querySelector('.chosen').textContent.endsWith('5'),'Pace HP');
        get('next').click();check(view('left')!==first,'Pace advance');
        get('prev').click();check(view('left')===first,'Pace back');
        get('play').click();check(get('play').textContent==='暂停','Pace play');
        get('turn').click();check(get('play').textContent==='播放' && get('step').value==='29','Pace seek');
        check(get('trials').children.length===6 && get('trials').textContent.includes('?'),'Pace dropout');
        check(doc.documentElement.scrollWidth<=width,'Pace plans overflow');
        const finish=()=>{get('step').value=get('step').max;get('step').dispatchEvent(new Event('input'))};
        finish();
        check(get('left-state').textContent==='三圈夺冠' && get('right-state').textContent==='血量耗尽','Pace finish');
        const before=view('right');
        pick('policy','Rush');
        check(get('right-state').textContent==='未夺冠' && view('right')!==before,'Pace rush');
        pick('policy','Cruise');pick('delay','0');
        check(get('right-title').textContent==='Cruise' && get('delay').selectedOptions[0].text.includes('先导'),'Pace pilot');
        check(get('losses').children.length===2,'Pace losses');
        for (const link of get('losses').children) {
          link.click();
          check(get('policy').value==='Meter','Pace failure compare');
          get('next').click();get('next').click();
          check(get('trials').children.length===9 && doc.documentElement.scrollWidth<=width,'Pace last turn');
          finish();check(get('left-state').textContent==='血量耗尽','Pace failure');
        }
        get('study').open=true;
        check(doc.documentElement.scrollWidth<=width && get('source').href.includes('nes-race-danmaku'),'Pace study');
        get('reset').click();check(get('prev').disabled,'Pace reset');
        frame.remove();continue;
      }
      if (get('leap-data-v1')) {
        const pick=(id,v)=>{get(id).value=v;get(id).dispatchEvent(new Event('change'))};
        const view=()=>get('screen').toDataURL();
        const first=view();
        check(get('seed').length===34 && get('policy').length===7,'Leap courses');
        check(first.length>1000 && get('saving').textContent==='25.9%','Leap totals');
        check(get('duration').textContent==='1,920' && get('jump').value==='128','Leap start');
        get('next').click();check(view()!==first,'Leap advance');
        get('prev').click();check(view()===first,'Leap back');
        get('play').click();check(get('play').textContent==='暂停','Leap play');
        pick('jump','184');
        check(get('play').textContent==='播放' && get('decision').textContent==='卡车','Leap seek');
        check(get('chart').querySelectorAll('rect').length===2,'Leap double obstacle');
        get('results').rows[3].querySelector('button').click();
        check(get('duration').textContent==='166' && get('explain').textContent.includes('失败'),'Leap short fall');
        check(get('chart').querySelectorAll('polyline').length===2,'Leap curves');
        pick('seed','5A6F');check(get('duration').textContent==='111','Leap pilot');
        const pilots=['Idle','Hold','Stop','Sparse','Fixed','Measured','Leap'];
        for(const p of pilots) {
          pick('policy',p);
          check(view().length>1000 && !get('decision').textContent.includes('undefined'),'Leap '+p);
          check(doc.documentElement.scrollWidth<=width,'Leap policy overflow '+p);
        }
        get('step').value=0;get('step').dispatchEvent(new Event('input'));
        check(get('prev').disabled,'Leap slider');
        get('study').open=true;
        check(doc.documentElement.scrollWidth<=width && get('source').href.includes('nes-runner'),'Leap study');
        get('reset').click();check(view()===first,'Leap reset');
        frame.remove();continue;
      }
      if (get('axis-data-v1')) {
        const pick=(id,i)=>{get(id).selectedIndex=i;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('screen').toDataURL();
        const score=()=>get('results').rows[4].cells[1].textContent;
        check(get('game').length===12 && get('goal').length===5 && get('deadline').length===5,'Axis cases');
        check(get('status').textContent.includes('15 帧') && get('miss').textContent.includes('误差 2 px'),'Axis jump');
        const sample=image();
        get('mark').click();check(image()!==sample,'Axis overlay');get('mark').click();
        const plans=get('plans').children;
        plans[1].click();check(get('hold').value==='6' && image()!==sample,'Axis stop comparison');
        plans[4].click();check(image()===sample && score()==='1305/1500','Axis full score');
        const rows=get('results').rows;
        check(rows[2].cells[1].textContent==='1331/1500' && rows[4].cells[3].textContent==='0.28'
              && rows[5].cells[3].textContent==='0.00','Axis oracle baseline');
        pick('scope',1);check(score().endsWith('/125'),'Axis single button');
        pick('game',2);pick('deadline',4);pick('goal',4);
        check(get('scene').textContent.includes('EDGERACE') && get('caption').textContent.includes('X ='),'Axis race');
        const first=image();
        get('hold').value=36;get('hold').dispatchEvent(new Event('input'));
        check(get('status').textContent.includes('手动') && image()!==first,'Axis manual hold');
        for(let i=0;i<12;i++){
          pick('game',i);pick('deadline',i%5);plans[i%6].click();
          check(get('source').href.startsWith('https://github.com/') && image().length>1000,'Axis source and frame');
        }
        get('study').open=true;
        check(doc.documentElement.scrollWidth<=width,'Axis overflow '+width);
        get('reset').click();check(image()===sample,'Axis reset');
        frame.remove();continue;
      }
      if (get('glide-data-v1')) {
        const pick=(id,value)=>{get(id).value=value;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('right').toDataURL();
        check(get('delay').length===73 && get('results').rows.length===4,'Glide cases');
        check(get('leftEnd').textContent.includes('694') && get('position').textContent.includes('684 /'),'failure timing');
        const before=image();
        get('mark').click();check(before!==image(),'Glide overlay');
        get('mark').click();const frozen=get('left').toDataURL();
        get('finish').click();
        check(frozen===get('left').toDataURL() && image()!==before && get('next').disabled,'paired finish');
        get('focus').click();check(before===image(),'seek to failure');
        pick('delay','19');check(get('leftEnd').textContent.includes('1205'),'second loss');
        pick('base','Mean');check(get('leftTitle').textContent.includes('平均'),'mean control');
        pick('base','Fitted');pick('delay','24');
        check(get('leftEnd').textContent.includes('917'),'fit alone');
        pick('delay','127');pick('subset','all');
        check(get('results').textContent.includes('/64'),'test population');
        get('play').click();check(get('play').textContent==='暂停','play');get('play').click();
        get('study').open=true;
        check(get('selection').textContent.includes('2.5') && get('fit').textContent.includes('曲线 2'),'calibration');
        check(doc.documentElement.scrollWidth<=width,'Glide overflow '+width);
        frame.remove();continue;
      }
      if (get('drift-data-v1')) {
        const pick=(id,n)=>{get(id).selectedIndex=n;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('screen').toDataURL();
        check(get('delay').length===9 && get('results').rows.length===3,'Drift cases');
        check(get('position').textContent.includes('1200 / 2400'),'sample time');
        const before=image();
        get('mark').click();
        check(before!==image() && get('track').children.length===48,'Drift overlay and inputs');
        get('events').firstElementChild.click();
        check(get('position').textContent.includes('300 /'),'first pickup');
        get('next').click();
        check(get('stats').querySelector('b').textContent==='1','score change');
        pick('policy',0);check(get('position').textContent.includes('312 /'),'same time');
        pick('mode',2);pick('policy',1);
        check(get('scene').textContent.includes('夜间') && get('end').textContent.includes('失败'),'reactive loss');
        get('flappy').click();pick('policy',2);pick('delay',4);
        check(get('end').textContent.includes('694') && get('events').children.length===3,'flight loss');
        pick('delay',8);get('finish').click();
        check(get('stats').querySelector('b').textContent==='9' && get('next').disabled,'survival cap');
        get('play').click();check(get('play').textContent==='暂停','play');
        get('play').click();get('falling').click();pick('policy',0);
        check(get('action').textContent==='松开' && get('mode').length===3,'idle');
        check(doc.documentElement.scrollWidth<=width,'Drift overflow '+width);
        frame.remove();continue;
      }
      if (get('insight-data-v1')) {
        const pick=(id,n)=>{get(id).selectedIndex=n;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('screen').toDataURL();
        check(get('sample').length===14 && get('results').rows.length===3,'Insight code cases');
        const before=image();
        get('mark').click();
        check(image()!==before,'feedback outline');
        get('mark').click();get('finish').click();
        check(get('story').textContent.includes('四盏绿灯') && +get('step').value===5,'solved puzzle');
        get('focus').click();
        check(image()===before,'seek to divergence');
        pick('strategy',0);get('finish').click();
        check(get('end').textContent.includes('用尽 10 次'),'failed puzzle');
        get('cards').click();
        check(get('sample').length===5 && get('story').textContent.includes('替换'),'card lookup');
        get('prev').click();
        check(get('position').textContent.includes('第 1 张'),'first card');
        get('next').click();get('finish').click();
        check(get('stats').textContent.includes('36 / 36') && get('stats').textContent.includes('79'),'full board');
        pick('sample',0);pick('strategy',0);get('finish').click();
        check(get('stats').textContent.includes('5 / 5'),'small board');
        get('code').click();
        check(image()===before,'reset puzzle');
        check(doc.documentElement.scrollWidth<=width,'Insight overflow '+width);
        frame.remove();continue;
      }
      if (get('maze')) {
        const pick=(id,value)=>{get(id).value=value;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('screen').toDataURL();
        check(get('levels').children.length===5 && get('results').rows.length===4,'Maze schedule');
        const before=image();
        get('risk').click();
        check(image()!==before,'Maze enemy overlay');
        get('risk').click();get('gem').click();
        check(+get('step').value>0 && image()!==before,'Maze pickup');
        get('levels').children[0].click();
        check(image()===before,'Maze seek');
        get('finish').click();
        check(get('gems').textContent==='257 / 257' && get('status').textContent==='CLEAR','Maze ending');
        get('prev').click();
        check(get('gems').textContent==='95 / 95','Maze final room');
        pick('policy','Search');
        check(get('results').rows[3].cells[4].textContent==='516','Maze branches');
        pick('policy','Avoid');pick('delay','24');
        check(get('finish').disabled && get('results').rows[1].cells[2].textContent==='245','Maze delay');
        pick('policy','Nearest');get('play').click();get('play').click();
        check(get('levels').children.length===1 && get('play').textContent==='播放','Maze stop');
        check(doc.documentElement.scrollWidth<=width,'Maze overflow '+width);
        frame.remove();continue;
      }
      if (get('compass')) {
        const pick=(id,n)=>{get(id).selectedIndex=n;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('action').toDataURL();
        check(get('game').length===21 && get('choice').length===4,'Compass schedule');
        const first=image();
        get('mark').click();
        check(image()!==first,'Compass boxes');
        get('mark').click();
        pick('choice',1);
        check(image()!==first,'Compass sequence');
        pick('mode',1);
        check(get('result').textContent.includes('12'),'Chase single');
        pick('mode',2);
        check(get('note').textContent.includes('通过复测'),'delayed check');
        pick('mode',3);
        check(get('choice').length>=2 && get('result').textContent.includes('目标'),'route lookup');
        pick('game',5);
        check(get('viewer').hidden,'unsupported');
        pick('game',6);pick('mode',0);
        check(get('choice').length===16,'grid');
        check(doc.documentElement.scrollWidth<=width,'Compass overflow '+width);
        frame.remove();continue;
      }
      if (get('scout')) {
        const select=(id,n)=>{get(id).value=n;get(id).dispatchEvent(new Event('change'))};
        const image=()=>get('screen').toDataURL();
        const before=image();
        check(get('probe').length===25 && get('scores').rows.length===4,'Scout schedule');
        get('next').click();
        check(image()!==before,'paddle probe');
        get('prev').click();
        check(image()===before,'idle control');
        get('overlay').click();
        check(image()!==before,'court overlay');
        get('overlay').click();
        select('offset',7);
        check(image()!==before && get('total').textContent.includes('25 ∶ 5'),'palette');
        select('game','pong');
        select('probe',24);
        check(get('speed').textContent.startsWith('4 ') && get('total').textContent.includes('40 ∶ 0'),'Pong');
        check(doc.documentElement.scrollWidth<=width,'Scout overflow '+width);
        frame.remove();continue;
      }
      if (get('rally')) {
        const select=(el,n)=>{el.value=n;el.dispatchEvent(new Event('change'))};
        const image=()=>get('court').toDataURL();
        check(get('results').rows.length===5 && get('events').children.length===3,'Rally schedule');
        check(get('score').textContent==='1 ∶ 3' && get('right').textContent.includes('178'),'locked score and target');
        const before=image();
        get('events').children[1].click();
        check(+get('frame').value===176 && image()!==before,'Rally seek to miss');
        get('events').children[0].click();
        check(image()===before,'Rally reconstruct earlier frame');
        get('next').click();get('back').click();
        check(+get('frame').value===60,'Rally step');
        select(get('game'),'pong');select(get('delay'),12);select(get('match'),2);
        check(get('streak').textContent.includes('14 次'),'Pong rally');
        check(get('comparison').textContent.includes('5 分'),'Pong mirror');
        check(doc.documentElement.scrollWidth<=width,'Rally phone overflow '+width);
        frame.remove();continue;
      }
      if (get('tracker')) {
        const game=get('game'),axis=get('axis');
        const select=(s,i)=>{s.value=i;s.dispatchEvent(new Event('change'))};
        const same=()=>get('fixed').toDataURL()===get('scaled').toDataURL();
        check(game.length===21 && get('list').children.length===21,'tracker games');
        check(!same() && get('estimate').className==='hit','measured rackets');
        get('idle').click();check(same(),'aligned idle frames');
        get('idle').click();get('overlay').click();check(!same(),'raw comparison');
        check(get('overlay').getAttribute('aria-pressed')==='false','overlay toggled');
        select(game,6);check(axis.length===2,'both grid axes');
        select(axis,1);get('targets').lastElementChild.click();
        check(get('hold').textContent.includes('3 次') && get('estimate').textContent.includes('72 px'),'grid taps');
        for(const [i,b] of [...get('list').children].entries()){
          b.click();check(+game.value===i,'tracker menu');
          check(doc.documentElement.scrollWidth<=width,'tracker width '+width);
        }
        select(game,5);check(get('viewer').hidden && get('evidence').textContent.includes('Length'),'load failure');
        select(game,3);check(get('viewer').hidden,'abstention');
        frame.remove();continue;
      }
      if (get('study') && get('pressed')) {
        const game=get('game'), data=JSON.parse(get('study').textContent);
        check(game.length===17 && get('list').children.length===17,'homebrew catalog');
        for(const [i,g] of data.games.entries()){
          get('list').children[i].click();
          check(get('title').textContent===g.name && get('panel').hidden===!!g.error,'homebrew selection');
          check(doc.documentElement.scrollWidth<=width,'homebrew overflow '+width);
        }
        game.value=3;game.dispatchEvent(new Event('change'));
        get('keys').children[4].click();
        const same=()=>get('idle').toDataURL()===get('pressed').toDataURL();
        get('times').children[0].click();
        check(same() && get('delta').textContent.includes('322'),'2048 before release');
        get('times').children[1].click();
        check(!same() && get('delta').textContent.includes('2,659'),'2048 after release');
        frame.remove();continue;
      }
      if (get('prism')) {
        const d=JSON.parse(get('prism').textContent);
        const scene=get('scene'),group=get('group'),style=get('style'),seed=get('seed');
        const select=(el,n)=>{el.value=n;el.dispatchEvent(new Event('change'))};
        const [old,probe,final]=get('steps').children;
        check(scene.length===5 && style.length===17 && seed.length===224,'Prism cohorts');
        check(get('summary').textContent.includes('448') && get('totals').textContent.includes('1,344'),'Prism totals');
        for(const [s,m] of Object.entries(d.demos)){
          select(scene,s);
          const r=d.rows[s].find(x=>x.id===m.seed);
          check(+seed.value===m.seed && style.value===s,'demo link');
          get('fork').click();
          check(get('base').src===get('test').src && +get('frame').value===r.fork,'same frame');
          check(get('leftKey').textContent!==get('rightKey').textContent,'different keys');
          get('result').click();
          check(get('base').src!==get('test').src && +get('frame').value===r.fork+m.tail.length,'different response');
          for(const [i,img] of [get('base'),get('test')].entries()){
            if(!img.complete)await new Promise(done=>{img.onload=img.onerror=done});
            check(img.naturalWidth===256 && img.naturalHeight===240 &&
              img.src.endsWith(d.images[m.videos[i].at(-3)]),'Prism cold clip');
          }
          get('next').click();get('next').click();
          check(get('next').disabled,'end of clip');
          get('prev').click();
          check(+get('frame').value===m.videos[0].length-1,'reverse');
          const destination=()=>get('edges').lastElementChild.lastElementChild.textContent;
          old.click();
          check(destination()==='状态 '+m.split.original && get('stage').textContent.includes(r.before+' 次'),'original edge');
          probe.click();
          check(destination()==='状态 '+(m.split.added??m.split.original),'diagnosed edge');
          final.click();
          check(get('verdict').textContent.includes(r.selected===null?'暂缓提交':'独立复核通过'),'decision');
          if(s==='early')check(get('cost').textContent.includes('离开第 5 步') && r.fork===3,'delayed departure');
          check(doc.documentElement.scrollWidth<=width,'Prism demo overflow '+width);
        }
        for(const [s,rows] of Object.entries(d.rows)){
          select(group,s);select(style,s);select(seed,rows.at(-1).id);
          check(get('decision').textContent.includes(rows.at(-1).after+' 次'),'Prism cost');
          check(get('summary').textContent.includes('224 例'),'cohort');
          check(doc.documentElement.scrollWidth<=width,'Prism lookup overflow '+width);
        }
        select(group,'prior');
        check(get('totals').textContent.includes('406,622') && get('summary').textContent.includes('1.91%'),'prior totals');
        select(group,'new');
        check(get('totals').textContent.includes('672') && get('summary').textContent.includes('896 例'),'new controls');
        frame.remove();continue;
      }
      if (get('pivot')) {
        const d=JSON.parse(get('pivot').textContent);
        const scene=get('scene'),group=get('group'),style=get('style'),seed=get('seed');
        const select=(el,n)=>{el.value=n;el.dispatchEvent(new Event('change'))};
        const png=async (s,index,i)=>{
          const img=get('test');
          if(!img.complete)await new Promise(done=>{img.onload=img.onerror=done});
          check(img.naturalWidth===256 && img.naturalHeight===240 &&
             img.src.endsWith(d.images[d.clips[s][index][i]]),'Pivot cold replay');
        };
        check(scene.length===7 && style.length===13 && seed.length===224,'Pivot cohorts');
        check(scene.value==='alias' && get('keys').lastElementChild.disabled,'alias stops on disagreement');
        await png('alias',6,5);
        check(get('base').src!==get('test').src && get('testInfo').textContent.includes('实测 10'),'disagreement');
        get('fork').click();
        check(get('base').src===get('test').src && +get('frame').value===5,'hidden state');
        check(get('summary').textContent.includes('2,016') && get('summary').textContent.includes('896'),'Pivot totals');
        for(const [s,clips] of Object.entries(d.clips)){
          select(scene,s);
          check(get('tails').children.length===Math.ceil(clips.length/8),'suffix controls');
          for(const [i,b] of [...get('tails').children].entries()){
            b.click();
            const keys=[...get('keys').children];
            check(keys.filter(k=>!k.disabled).length===Math.min(8,clips.length-i*8),'tested keys');
            keys[0].click();
            get('last').click();
            check(get('next').disabled,'release');
            await png(s,i*8,7);
            get('prev').click();
            check(+get('frame').value===7,'seek back');
            check(doc.documentElement.scrollWidth<=width,'Pivot viewer overflow '+width);
          }
        }
        for(const [s,rows] of Object.entries(d.rows)){
          select(group,s);select(style,s);select(seed,rows.at(-1).id);
          const record=rows.at(-1);
          check(get('profiles').children.length===record.hits.length,'all candidate routes');
          check(get('profiles').querySelectorAll('.fork').length===record.profiles.length,'fork rows');
          check(get('decision').textContent.includes(record.trials+' 次'),'per-variant cost');
          check(doc.documentElement.scrollWidth<=width,'Pivot profile overflow '+width);
        }
        select(group,'controls');
        check(get('totals').children[1].children[3].textContent==='224','count-only failures');
        select(group,'prior');
        check(get('contextNote').textContent.includes('289,216'),'prior group cost');
        frame.remove();continue;
      }
      if (get('horizon')) {
        const data=JSON.parse(get('horizon').textContent);
        const style=get('style'),seed=get('seed'),stages=get('stages'),frameNo=get('frame');
        const select=(el,n)=>{el.value=n;el.dispatchEvent(new Event('change'))};
        const png=async (s,i)=>{
          const img=get('screen');
          if(!img.complete)await new Promise(done=>{img.onload=img.onerror=done});
          check(img.naturalWidth===256 && img.naturalHeight===240 && img.src.endsWith(data.demo[s][i]),'Horizon replay');
        };
        check(style.length===9 && seed.length===224 && stages.children.length===6,'Horizon defaults');
        check(get('summary').textContent.includes('10.76%') && get('summary').textContent.includes('257'),'all conditions');
        check(get('totals').children.length===6 && get('totals').textContent.includes('241,085'),'all costs');
        check(get('outcome').textContent==='发现歧义','rival found');
        stages.firstElementChild.click();
        check(get('stageNote').textContent.includes('44 个动作'),'initial frontier');
        get('limited').click();
        check(get('reason').textContent.includes('仅剩 8 次') && get('reason').textContent.includes('还需 9 次'),'budget floor');
        get('full').click();
        for(const [j,s] of Object.keys(data.demo).entries()){
          select(style,s);
          check(!get('player').hidden && +frameNo.value===6-j,'real frame');
          check(get('group').value===s && get('routes').children.length===2,'linked cohort');
          await png(s,5-j);
          frameNo.value=8;frameNo.dispatchEvent(new Event('input'));
          await png(s,7);
          check(get('next').disabled,'hold');
          get('split').click();
          check(+frameNo.value===6-j,'split step');
          check(doc.documentElement.scrollWidth<=width,'Horizon replay overflow '+width);
        }
        select(seed, data.rows.clean.at(-1).id);
        for(const [s,rows] of Object.entries(data.rows)){
          select(get('group'),s);
          check(get('player').hidden && !get('facts').hidden && style.value===s,'individual record');
          for(const [b,k] of [['limited',5],['full',3]]){
            get(b).click();
            const item=rows.at(-1),n=item.costs[k][0];
            check(stages.children.length===item.steps.filter(a=>a[1]<n).length,'stage prefix');
            check(get('metrics').children[1].querySelector('b').textContent===n+' 次','observed cost');
            check(doc.documentElement.scrollWidth<=width,'Horizon table overflow '+width);
          }
        }
        select(style,'clean');
        check(get('outcome').textContent==='复核通过' && get('summary').textContent.includes('0.00%'),'unique');
        select(seed,data.rows.clean.find(r=>r.hits[0][1]>100).id);
        get('limited').click();
        check(stages.children.length===0 && get('reason').textContent.includes('尚未发现'),'no candidate');
        get('demo').click();
        check(seed.value==='1' && style.value==='fork6' && !get('player').hidden,'restore demo');
        frame.remove();continue;
      }
      if (get('crosscheck')) {
        const d=JSON.parse(get('crosscheck').textContent);
        const style=get('style'),seed=get('seed'),frameNo=get('frame'),cap=get('budget');
        const setInput=(el,n)=>{el.value=n;el.dispatchEvent(new Event('input'))};
        const select=(el,n)=>{el.value=n;el.dispatchEvent(new Event('change'))};
        const mode=i=>get('totals').querySelectorAll('button')[i].click();
        const png=async (s,i)=>{
          const img=get('screen');
          if(!img.complete)await new Promise(done=>{img.onload=img.onerror=done});
          check(img.naturalWidth===256 && img.naturalHeight===240 && img.src.endsWith(d.demo[s].frames[i]),'shared PNG');
        };
        check(seed.length===224 && style.length===7 && get('explain').textContent.includes('39.3%'),'Crosscheck defaults');
        for(const [i,b] of [...get('forks').children].entries()){
          b.click();
          const s=b.value;
          check(style.value===s && +frameNo.value===6-i && get('route').querySelectorAll('button').length===12,'branch controls');
          await png(s,5-i);
          get('route').querySelector('button').click();
          check(get('prev').disabled,'first step');
          get('split').click();check(+frameNo.value===6-i,'jump to split');
          get('end').click();get('next').click();get('next').click();
          check(get('next').disabled,'end hold');
          await png(s,7);
          check(get('cards').textContent.includes('224 / 224'),'all rivals detected');
          check(doc.documentElement.scrollWidth<=width,'Crosscheck overflow '+width);
        }
        for(const s of Object.keys(d.rows)){
          select(style,s);
          select(seed,d.rows[s].at(-1)[0]);
          for(const i of [0,1,2,3,4,5]){
            mode(i);
            const row=get('trace').children[i],expected=d.rows[s].at(-1)[i+1];
            check(row.classList.contains('focus') && +row.children[2].textContent===expected[0],'observed stop');
          }
          check(doc.documentElement.scrollWidth<=width,'scope overflow '+width);
        }
        select(style,'twin');select(seed,1);mode(1);
        setInput(cap,75);check(get('trace').children[1].textContent.includes('未完成'),'before second hit');
        setInput(cap,76);check(get('trace').children[1].textContent.includes('保留判断'),'second hit');
        setInput(cap,11);check(get('legend').textContent.includes('未完 224'),'calibration budget');
        get('reset').click();mode(0);
        check(get('legend').textContent.includes('误停 55') && get('cards').textContent.includes('12,897'),'first hit baseline');
        frame.remove();continue;
      }
      if (get('context-study')) {
        const d=JSON.parse(get('context-study').textContent);
        const group=get('style'), map=get('map'), slider=get('frame');
        check(map.children.length===224 && d.rows.length===224 && group.value==='copy','Context cohort');
        check(get('limit').textContent.includes('55 / 224'),'visible counterexample');
        const images=async (style,delta)=>{
          const imgs=[get('win'),get('loss')];
          await Promise.all(imgs.map(img=>img.complete ? null : new Promise(resolve=>{
            img.onload=img.onerror=resolve;
          })));
          for(const [j,s] of ['clean',style].entries()){
            const clip=d.demo[s], img=imgs[j];
            check(img.naturalWidth===256 && img.naturalHeight===240 &&
              img.src.endsWith(clip.frames[clip.route.length-1+delta]),'aligned replays');
          }
          check(doc.documentElement.scrollWidth<=width,'Context overflow '+width);
        };
        for(const b of get('scenarios').children){
          b.click();
          check(group.value===b.value && +slider.value===0,'condition');
          await images(b.value,0);
          check((get('win').src===get('loss').src)===(b.value!=='badge'),'identical endpoint');
          get('prior').click();
          await images(b.value,-1);
          check((get('win').src===get('loss').src)===(b.value==='twin'),'distinguishing history');
          slider.value=slider.min;slider.dispatchEvent(new Event('input'));
          check(get('prev').disabled,'first aligned frame');
          get('end').click();get('next').click();get('next').click();
          check(get('next').disabled,'released frames');
          await images(b.value,2);
        }
        for(const [index,s] of d.styles.entries()){
          group.value=s;group.dispatchEvent(new Event('change'));
          check(map.querySelectorAll('.saved').length===([0,90,90,0][index]),'corrected losses');
          check(map.querySelectorAll('.missed').length===(s==='twin'?55:0),'unresolved losses');
          check(get('cards').lastChild.querySelector('b').textContent===(s==='twin'?'224':'0')+' / 224','audit');
          for(const i of [0,1,223]){
            map.children[i].click();
            const row=d.rows[i];
            check(get('one').textContent.includes('Relay '+row[0]) &&
              get('one').textContent.includes('Context 第 '+row[index+1][1][1]+' 次'),'per-case probes');
          }
          check(doc.documentElement.scrollWidth<=width,'Context map overflow '+width);
        }
        frame.remove();continue;
      }
      if (get('fusion')) {
        const d=JSON.parse(get('fusion').textContent);
        const slider=get('frame');
        check(get('warning').textContent.includes('128 / 128') && get('losses').children.length===3,'adverse controls');
        check(get('stats').textContent.includes('736 / 736') && get('stats').textContent.includes('+0.27%'),'Fusion totals');
        check(get('cases').children.length===6,'route count');
        for(const b of get('cases').children){
          b.click();
          const r=d.demo[b.value],n=r.route.length;
          const clips=[r.images,...(r.comparisons||[])];
          const images=async i=>{
            const imgs=[...get('shots').querySelectorAll('img')];
            await Promise.all(imgs.map(img=>img.complete ? null : new Promise(resolve=>{
              img.onload=img.onerror=resolve;
            })));
            check(imgs.length===clips.length && imgs.every((img,j)=>
              img.naturalWidth===256 && img.naturalHeight===240 && img.src.endsWith(clips[j][i])),'synchronised PNGs');
            check(doc.documentElement.scrollWidth<=width,'Fusion overflow '+width);
          };
          check(get('facts').lastChild.querySelector('b').textContent===String(r.check.contrast?.joint??'—'),'shared RAM');
          check(get('shots').querySelectorAll('rect').length===r.check.regions.length,'Fusion features');
          check(get('verdict').classList.contains('warn')===['relay','damaged'].includes(b.value),'truth vs match');
          await images(n-1);
          get('prev').click();
          check(!get('shots').querySelector('rect'),'no early boxes');
          slider.value=1;slider.dispatchEvent(new Event('input'));
          await images(0);
          get('end').click();get('next').click();get('next').click();
          check(get('next').disabled && +slider.value===n+2,'two release frames');
          await images(n+1);
        }
        get('overlay').click();check(get('shots').classList.contains('plain'),'unmarked');
        get('overlay').click();check(!get('shots').classList.contains('plain'),'marked');
        for(const [name,g] of Object.entries(d.groups)){
          get('group').value=name;get('group').dispatchEvent(new Event('change'));
          check(get('stats').textContent.includes(g.fusion.passed+' / '+g.n),'group selection');
          check(get('costs').lastChild.lastChild.textContent===g.fusion.logical.toLocaleString('en-US'),'total frames');
          check(doc.documentElement.scrollWidth<=width,'cost overflow '+width);
        }
        frame.remove();continue;
      }
      if (get('regions')) {
        const d=JSON.parse(get('regions').textContent);
        const select=(name,v)=>{get(name).value=v;get(name).dispatchEvent(new Event('change'))};
        const styles=get('styles').querySelectorAll('button');
        check(d.rows.length===736 && get('total').textContent.includes('704'),'region totals');
        check(get('cost').textContent.includes('69.6%') && get('warning').textContent.includes('112'),'costs and decoys');
        get('overlay').click();check(get('shots').classList.contains('no-box'),'unmarked');
        get('overlay').click();check(!get('shots').classList.contains('no-box'),'marked');
        for(const game of d.games){
          select('preview',game);select('game',game);
          check(get('seed').length===(game==='Weave'?224:256),'region cohort');
          for(const [i,b] of [...styles].entries()){
            b.click();
            const key=d.styles[i],imgs=[...get('shots').querySelectorAll('img')];
            // Chrome can exhaust its virtual time budget before decode()
            // schedules a paint. Wait for loading, then verify the PNG size.
            await Promise.all(imgs.map(img=>img.complete ? null : new Promise(resolve=>{
              img.onload=img.onerror=resolve;
            })));
            check(imgs.length===2 && imgs.every(img=>img.naturalWidth===256),'region frame');
            check(imgs[1].src.endsWith(d.demo[game][key].image),'region image switch');
            check(get('shots').querySelectorAll('rect').length===(key==='damaged'?3:4),'region boxes');
            const r=d.rows.filter(row=>row[0]===game).at(-1);
            select('seed',r[1]);
            for (const [m,v] of r[2][i].entries()){
              check(get('trace').children[m].querySelector('b').textContent===String(v[0]),'paired probes');
            }
            check(doc.documentElement.scrollWidth<=width,'regions overflow '+width);
          }
        }
        get('example').click();
        check(get('seed').value==='7' && get('trace').textContent.includes('64 / 101'),'missed lamp');
        check([...get('miss').querySelectorAll('img')].every(v=>v.naturalWidth===256),'Pulse frames');
        frame.remove();continue;
      }
      if (get('beacon')) {
        const d=JSON.parse(get('beacon').textContent);
        const select=(name,i)=>{get(name).selectedIndex=i;get(name).dispatchEvent(new Event('change'))};
        check(get('cards').textContent.includes('63.9%') && d.cases.length===224,'Beacon totals');
        check(get('case').value==='128' && get('events').children.length===2,'first trap');
        check(get('shots').querySelectorAll('rect').length===4,'feature boxes');
        check([...get('shots').querySelectorAll('img')].every(v=>v.naturalWidth===256),'cold PNGs');
        get('toggle').click();check(get('shots').classList.contains('plain'),'raw');
        get('toggle').click();check(!get('shots').classList.contains('plain'),'overlay');
        get('metric').lastElementChild.click();
        check(get('bars').textContent.includes('198,585'),'camera cost');
        get('metric').firstElementChild.click();check(get('bars').textContent.includes('32,725'),'probes');
        for(const [i,n] of [224,34,112].entries()){
          select('scope',i);
          check(get('case').options.length===n,'scope');
          for(const index of [0, n-1]){
            select('case',index);
            const r=d.cases.find(x=>x.id===+get('case').value);
            for(const [j,key] of ['first','visual','combined','blocked'].entries()){
              get('rule').children[j].click();
              const a=r[key];
              check(get('events').children.length===a.checks.length,'check count');
              check(get('total').textContent.includes(String(a.probes)+' /'),'trial cost');
              check(get('status').textContent.includes(a.correct===null?'全图':a.correct?'通过':'误停'),'verdict');
              check(doc.documentElement.scrollWidth<=width,'Beacon overflow '+width);
            }
          }
        }
        frame.remove();continue;
      }
      if (get('stride')) {
        const data=JSON.parse(get('stride').textContent);
        const select=(id,i)=>{get(id).selectedIndex=i;get(id).dispatchEvent(new Event('change'))};
        const budget=n=>{get('budget').value=n;get('budget').dispatchEvent(new Event('input'))};
        check(data.cases.length===224 && get('hash').textContent===data.model_sha256,'Stride evidence');
        check(get('cards').textContent.includes('19.1%') && get('case').value==='101','summary');
        check(get('bars').lastElementChild.textContent.includes('89 / 224'),'100 probes');
        check(get('map').children.length===256 && get('route').children.length===9,'map and path');
        for(const [i,n] of [224,213,11,112].entries()){
          select('scope',i);
          check(get('map').querySelectorAll('button').length===n && get('case').length===n,'filter');
          budget(37);check(get('bars').lastElementChild.textContent.includes('0 / '+n),'lower bound');
          budget(260);check(get('bars').lastElementChild.textContent.includes(n+' / '+n),'upper bound');
          for(const id of ['best','worst']){
            get(id).click();
            const s=data.cases.find(r=>r.id===+get('case').value);
            const rank=()=>[...get('moves').querySelectorAll('b')].map(b=>+b.textContent);
            check(JSON.stringify(rank())===JSON.stringify(s.first),'finish ranks');
            get('route').firstElementChild.click();
            check(rank().every(k=>k===s.milestones[0][0]),'root calibration');
            get('route').lastElementChild.click();
            check(doc.documentElement.scrollWidth<=width,'Stride overflow '+width);
          }
          get('map').querySelector('button').click();
          check(get('case').selectedIndex===0,'case selection');
          select('case',n-1);
          check(get('map').querySelector('.selected').dataset.id===get('case').value,'map selection');
        }
        frame.remove();continue;
      }
      if (get('recall')) {
        const {cases}=JSON.parse(get('recall').textContent);
        const change=(id,i)=>{get(id).selectedIndex=i;get(id).dispatchEvent(new Event('change'))};
        check(cases.length===7 && get('summary').textContent.includes('2,299'),'Recall totals');
        for(const [i,c] of cases.entries()){
          change('case',i);
          check(get('stages').children.length===c.phases.length,'phase count');
          for(const [j,s] of c.phases.entries()){
            get('stages').children[j].click();
            check(get('proof').textContent===s.probe_sha256,'phase trace');
            check(get('pixels').querySelectorAll('.fresh').length===s.fresh,'fresh');
            check(get('pixels').querySelectorAll('.audit').length===s.verified,'verified');
            check(get('pixels').querySelectorAll('.skipped').length===s.restored-s.verified,'skipped');
            check(get('review').hidden===!s.reviews && get('empty').hidden===!!s.reviews,'review gate');
            check(doc.documentElement.scrollWidth<=width,'Recall overflow '+width);
          }
          for(const [k,r] of c.routes.entries()){
            change('sink',k);
            check(get('png').src.endsWith(r.images.at(-1)) && get('next').disabled,'last frame');
            if(!r.finish)check(get('caption').textContent.includes('暂停导出'),'trap');
            if(r.images.length>1){
              get('prev').click();check(get('png').src.endsWith(r.images.at(-2)),'previous');
              get('next').click();check(get('next').disabled,'next');
              get('scrub').value='1';get('scrub').dispatchEvent(new Event('input'));
              check(get('prev').disabled && get('png').src.endsWith(r.images[0]),'first');
            }
          }
        }
        for(const [i,b] of [...get('metrics').children].entries()){
          b.click();check(get('bars').children.length===7,'cost bars');
          get('bars').firstElementChild.querySelector('button').click();
          check(get('case').selectedIndex===0,'cost navigation');
          check(get('stages').children[i===2?3:2].getAttribute('aria-pressed')==='true','stage');
        }
        frame.remove();continue;
      }
      if (get('rewind')) {
        const {cases}=JSON.parse(get('rewind').textContent);
        const change=(id,i)=>{get(id).selectedIndex=i;get(id).dispatchEvent(new Event('change'))};
        check(cases.length===7 && get('list').rows.length===7,'snapshot cases');
        check(get('summary').textContent.includes('2,263'),'probe totals');
        for(const [i,s] of cases.entries()){
          change('case',i);
          check(get('proof').textContent===s.probe_sha256,'RAM proof');
          check(get('range').max===String(s.trials),'range');
          check(get('frame').hidden===!s.reviews.length,'unscored control');
          for(const [j,b] of [...get('metrics').children].entries()){
            b.click();check(b.getAttribute('aria-pressed')==='true','metric');
            check(get('bars').children.length===3,'three policies');
            if(j===1)check(get('bars').lastElementChild.textContent.includes(
              s.engines.snapshot.cost.advanced.toLocaleString('zh-CN')),'advanced frames');
          }
          if(s.finish){
            get('jump').click();
            check(get('cells').children.length===s.finish,'route length');
            check(get('cells').querySelectorAll('.saved').length===s.probes[s.first-1][3],'reused prefix');
            check(get('range').value===String(s.first),'first visit');
            check(get('alternative').options.length===35,'siblings');
            change('alternative',0);
            check(get('alternative').selectedIndex===0,'alternate key');
          }else check(get('jump').disabled,'single mask');
          if(s.reviews.length===2){
            get('swap').click();check(get('verdict').textContent.includes('失败'),'losing sink');
            check(get('cells').children.length===1,'failed input');
            get('swap').click();check(get('verdict').textContent.includes('通关'),'winning sink');
          }
          get('range').value=1;get('range').dispatchEvent(new Event('input'));
          check(get('back').disabled && get('alternative').disabled,'calibration');
          get('forward').click();check(get('cells').children.length===3,'second calibration');
          get('back').click();check(get('range').value==='1','previous');
          get('range').value=s.trials;get('range').dispatchEvent(new Event('input'));
          check(get('forward').disabled,'end of trace');
          check(doc.documentElement.scrollWidth<=width,'Rewind overflow '+width);
        }
        get('list').rows[0].querySelector('button').click();
        check(get('case').selectedIndex===0,'table navigation');
        frame.remove();continue;
      }
      if (get('weave')) {
        const {sets,rotation}=JSON.parse(get('weave').textContent);
        check(sets.length===7 && get('run').options.length===7,'Weave runs');
        check(get('first').textContent==='#47','initial transfer');
        const change=(id,i)=>{
          get(id).selectedIndex=i;
          get(id).dispatchEvent(new Event('change'));
        };
        for(const [i,s] of sets.entries()){
          change('run',i);
          check(get('count').textContent===String(s.trials),'trial total');
          check(get('blank').hidden===!!s.reviews.length,'empty state');
          check(get('probe').options.length===(s.singles?9:35),'action menu');
          for(const [k,r] of s.reviews.entries()){
            if(s.reviews.length>1)get('sinks').children[k].click();
            check(get('timeline').children.length===r.route.length,'route length');
            check(get('status').classList.contains('bad')===!r.finish,'false goal');
            for(const [j,mask] of r.route.entries()){
              get('timeline').children[j].click();
              check(get('screen').src==='data:image/png;base64,'+r.images[j],'recorded frame');
              check(get('probe').value===String(mask),'applied input');
              for(const bit of [1,2,4,8,16,32,64,128])
                check(get('k'+bit).classList.contains('on')===!!(bit&mask),'pad light');
            }
          }
          check(doc.documentElement.scrollWidth<=width,'Weave overflow '+width);
        }
        get('all').rows[0].querySelector('button').click();
        get('prev').click();check(get('clock').textContent==='8 / 9 帧','rewind');
        get('next').click();get('play').click();
        check(get('clock').textContent==='1 / 9 帧','playback restart');get('play').click();
        change('probe',0);check(get('response').textContent.includes('原状态'),'test wait');
        get('modelTab').click();
        check(!get('models').hidden && get('game').hidden,'model tab');
        check(get('totals').rows.length===4 && get('totals').rows[3].cells[4].textContent==='375','controls');
        for(const [i,m] of rotation.entries()){
          change('rotation',i);
          for(const [j,b] of m.beats.entries()){
            change('beat',j);
            check(get('votes').children.length===7 && get('choices').rows.length===7,'seven votes');
            check(get('votes').querySelectorAll('.correct').length===1,'winning tap');
            check(get('choices').querySelectorAll('.tag').length===7,'selected positions');
            check(get('voteText').textContent.includes(b.tie?'并列':'唯一'),'tie handling');
          }
        }
        check(doc.documentElement.scrollWidth<=width,'vote overflow '+width);
        get('gameTab').click();check(!get('game').hidden,'return to viewer');
        frame.remove();
        continue;
      }
      if (get('tempo')) {
        const sets = JSON.parse(get('tempo').textContent).sets;
        check(sets.length===28&&get('runs').options.length===28,'timing runs');
        check(get('totals').children.length===5,'four strategies');
        for(const [i,s] of sets.entries()){
          get('runs').selectedIndex=i;
          get('runs').dispatchEvent(new Event('change'));
          check(get('screen').src.startsWith('data:image/png;base64,iVBOR'),'verified frame');
          check(get('sequence').children.length===18,'input frames');
          for (const [j,b] of s.beats.entries()){
            get('beats').children[j].click();
            check(get('traces').children[b.hold-1].classList.contains('picked'),'highlight hold');
            check(get('sequence').querySelectorAll('span:not(.dim)').length===b.hold+b.gap+1,'segment');
            check(get('attempts').children.length===b.attempts.length,'attempts');
            check(get('attempts').lastElementChild.classList.contains('win'),'tap');
          }
          check(doc.documentElement.scrollWidth<=width,'timing overflow '+width);
        }
        frame.remove();
        continue;
      }
      if (get('chords')) {
        const report = JSON.parse(get('chords').textContent);
        const sets = report.sets || [report];
        check(get('run').options.length === sets.length,'experiment choices');
        for(const [i,s] of sets.entries()){
          get('run').selectedIndex=i;
          get('run').dispatchEvent(new Event('change'));
          check(get('metrics').children.length===4,'summary cards');
          check(get('screen').src.startsWith('data:image/png;base64,iVBOR'),'screenshot');
          check(get('effect').children.length===s.effects.length,'effect buttons');
          for(const [j,e] of s.effects.entries()){
            get('effect').children[j].click();
            check(get('signals').children.length===5,'control traces');
            check(get('signals').querySelectorAll('.onset').length===1,'delay onset');
            check(get('signals').lastElementChild.children[e.changes[0].lag+1].classList.contains('onset'),'correct delay');
          }
          get('nodes').children[0].click();
          check(get('pos').textContent==='S00','first state');
          if(s.result.finish){
            get('film').lastElementChild.click();
            check(get('pos').textContent.startsWith('第 '+s.result.finish+' 帧'),'replay length');
          }
          if(s.guess!=null && s.profile && s.guess!==s.result.node)check(!get('warning').hidden,'false goal warning');
          check(doc.documentElement.scrollWidth<=width,'chord overflow '+width);
        }
        if(report.sets){
          get('runs').children[1].click();
          check(get('run').selectedIndex===0,'select first row');
        }
        frame.remove();
        continue;
      }
      if (get('learn')) {
        const data=JSON.parse(get('learn').textContent);
        for(let i=0;i<get('cart').options.length;i++){
          get('cart').selectedIndex=i;
          get('cart').dispatchEvent(new Event('change'));
          for(let k=0;k<get('case').options.length;k++){
            get('case').selectedIndex=k;
            get('case').dispatchEvent(new Event('change'));
            check(get('metrics').children.length===4,'experiment summary');
            check(get('screen').src.startsWith('data:image/png;base64,iVBOR'),'experiment image');
            get('turns').children[0].click();
            check(get('keys').children.length===9,'matched actions');
            get('keys').children[0].click();
            check(get('count').textContent.startsWith('0 '),'idle counterfactual');
            get('keys').children[1].click();
            check(get('effects').children.length>0,'RAM differences');
            if(get('route').children.length){
              get('route').lastElementChild.click();
              check(get('view').textContent==='通关重放','winning replay');
            }
            check(doc.documentElement.scrollWidth<=width,'learner overflow '+width);
          }
          if(data.sets){
            get('table').children[1].click();
            check(get('case').selectedIndex===0,'switch from matrix');
          }
        }
        frame.remove();
        continue;
      }
      if (get('plans')) {
        const report = JSON.parse(get('plans').textContent);
        const sets = report.sets || [report];
        if(report.images){
          check(get('summary').children.length===2,'two CPU histories');
          check(get('screen').src.startsWith('data:image/png;base64,iVBOR'),'interned screenshot');
        }
        for(const [i, game] of sets.entries()){
          get('games').children[i].click();
          check(get('board').querySelectorAll('button').length===game.players.length,'planner standings');
          if (game.players[0].memory) {
            check(get('probePanel').hidden,'no new probes');
            check(get('choices').children.length===0,'no new decisions');
            check(get('preview').textContent.includes('第 1 帧'),'actual replay');
            get('winning').lastElementChild.click();
            check(get('caption').textContent.includes('采样'),'timeline units');
            check(get('preview').textContent.includes('第 '+game.players[0].finish+' 帧'),'final frame');
            check(doc.documentElement.scrollWidth<=width,'memory overflow '+width);
            continue;
          }
          check(get('keys').children.length===9,'planned batches');
          check(get('choices').children.length>=2,'pending states');
          check(get('choices').querySelectorAll('.chosen').length===1,'selected state');
          get('rounds').children[0].click();
          check(get('choices').children.length===1,'forced root');
          get('keys').children[6].click();
          check(get('preview').textContent.startsWith('S'),'target preview');
          get('metric').value='time_us';
          get('metric').dispatchEvent(new Event('change'));
          get('board').querySelector('[data-name="FIFO"]').click();
          check(get('winning').children.length===(game.profile==='Dock 37'?7:3),'verified route');
          get('play').click();
          check(get('play').textContent==='暂停','playback');
          get('play').click();
          check(doc.documentElement.scrollWidth<=width,'planner overflow '+width);
        }
        frame.remove();
        continue;
      }
      if (get('survey')) {
        const input = JSON.parse(get('survey').textContent);
        const sets = input.sets || [input];
        for (const [i,d] of sets.entries()) {
          get('switch').children[i].click();
          check(get('count').textContent === String(d.states), 'survey size');
          check(get('state').textContent==='S00', 'survey start');
          check(get('graph').querySelectorAll('g').length===d.states, 'discovery graph');
          check(get('strip').children.length===d.path.length, 'route length');
          if(d.candidate){
            for(const b of d.candidate.slice(d.boot))get('pad').children[d.actions.indexOf(b)].click();
            check(get('status').textContent.includes('候选终点'), 'survey manual route');
            get('home').click();
            get('graph').querySelector('[data-id="1"]').dispatchEvent(new MouseEvent('click'));
            check(get('state').textContent==='S01', 'state jump');
            get('strip').children[0].click();
            get('play').click();
            check(get('play').textContent==='暂停','survey play');
            get('play').click();
          } else {
            check(get('play').disabled, 'abstain on unresolved routes');
          }
          check(doc.documentElement.scrollWidth <= width, 'survey overflow '+width);
        }
        frame.remove();
        continue;
      }
      if (get('quest')) {
        check(get('screen').naturalWidth === 256, 'quest image');
        check(get('tabs').children.length === 2 && get('total').textContent==='256', 'quest trials');
        check(get('phase').textContent.includes('开始菜单'), 'menu');
        get('events').querySelector('[data-kind=fall]').click();
        check(get('phase').textContent.includes('失败'), 'fall');
        get('events').querySelector('[data-kind=return]').click();
        check(get('phase').textContent.includes('飞行中'), 'respawn');
        get('events').querySelector('[data-kind=stage]').click();
        check(get('phase').textContent.includes('第 2 关'), 'next leg');
        get('tabs').children[1].click();
        check(get('steps').children.length === 11 && get('key').textContent==='START','cold route');
        get('goal').click();
        check(get('phase').textContent.includes('已达标'), 'finish');
        get('prev').click();
        check(get('counter').textContent === '010 / 011', 'reverse step');
        get('play').click();
        check(get('play').textContent.includes('暂停'),'quest play');
        get('play').click();
        check(doc.documentElement.scrollWidth <= width, 'route overflow ' + width);
        frame.remove();
        continue;
      }
      if (get('cpu') && JSON.parse(get('match').textContent).cpu) {
        get('roster').children[0].click();
        check(!get('cpu').hidden && get('model-bars').children.length === 9, 'nine action logits');
        get('frames').children[7].click();
        check(get('latency').textContent.includes('第 8 帧'), 'latency follows frame');
        check(get('model-bars').querySelector('.chosen').textContent.startsWith(get('key').textContent),
              'selected action matches replay');
        get('roster').children[1].click();
        check(get('cpu').hidden, 'telemetry isolated from baseline');
        frame.remove();
        continue;
      }
      if (get('roster')) {
        check(get('admin').hidden, 'offline controls');
        check(get('screen').naturalWidth === 256, 'studio PNG');
        check(get('standings').children.length > 0, 'group standings');
        get('metric').value = 'time_us';
        get('metric').dispatchEvent(new Event('change'));
        check(get('standings').textContent.includes(' ms'), 'wall clock table');
        if (get('tag').textContent.includes('ECHO')) {
          check(get('counter').textContent === '08 / 16', 'delayed route');
          check(get('roster').children.length === 4, 'research roster');
          check(!get('study').hidden && get('evidence').textContent.includes('0x008C'), 'learned offset');
          check(get('finding').textContent.includes('延迟 2 帧'), 'learned delay');
          check(get('standings').children.length === 2, 'research isolation');
          get('frames').children[2].click();
          check(get('metrics').rows[0].cells[1].textContent === '48', 'delayed response');
          get('standings').querySelector('button').click();
          check(get('study').hidden, 'hide other player study');
          check(doc.documentElement.scrollWidth <= width, 'echo overflow ' + width);
          frame.remove();
          continue;
        }
        check(get('roster').children.length === 3, 'roster');
        check(get('counter').textContent === '11 / 16', 'initial goal');
        check(get('bound').textContent === '5 / 5 唯一匹配', 'RAM matches');
        check(get('metrics').rows[0].cells[3].textContent === '0x006C', 'discovered x address');
        get('frames').children[5].click();
        check(get('key').textContent === '↑', 'observed button');
        const row = get('metrics').rows[0];
        check(row.cells[1].textContent === '48' && row.cells[2].textContent === '48', 'x values');
        check(!get('sound').disabled && frame.contentWindow.samples().length > 12000, 'decoded PCM');
        get('roster').children[2].click();
        check(get('bound').textContent.startsWith('1 / 5'), 'no false matches');
        get('play').click();
        check(get('play').textContent.includes('暂停'), 'studio play');
        get('play').click();
        check(doc.documentElement.scrollWidth <= width, 'studio overflow ' + width);
        frame.remove();
        continue;
      }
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
                          capture_output=True, text=True, timeout=60)
    state = re.search(r'<body data-test="([^"]+)"', proc.stdout)
    assert state and state[1] == "ok", (state[1] if state else proc.stderr[-1100:])
    if sys.argv[2:] == ["detour"]:
        assert 'id="detour-data-v1"' in Path(sys.argv[1]).read_text()
        print("Detour UI passed seven widths, replay, rewinds, disk moves and firing times")
    elif sys.argv[2:] == ["vigil"]:
        assert 'id="vigil-data-v1"' in Path(sys.argv[1]).read_text()
        print("Vigil UI passed seven widths, two games, early exits, motion checks and abnormal states")
    elif sys.argv[2:] == ["pace"]:
        assert 'id="pace-data-v1"' in Path(sys.argv[1]).read_text()
        print("Pace UI passed seven widths, 40 starts, four drivers, branch evidence and both losses")
    elif sys.argv[2:] == ["leap"]:
        assert 'id="leap-data-v1"' in Path(sys.argv[1]).read_text()
        print("Leap UI passed seven widths, 34 tracks, seven policies, jump curves and playback")
    elif sys.argv[2:] == ["axis"]:
        assert 'id="axis-data-v1"' in Path(sys.argv[1]).read_text()
        print("Axis UI passed seven widths, twelve controls, hold selection, target overlays and scores")
    elif sys.argv[2:] == ["glide"]:
        assert 'id="glide-data-v1"' in Path(sys.argv[1]).read_text()
        print("Glide UI passed seven widths, aligned controls, failures, calibration and comparisons")
    elif sys.argv[2:] == ["drift"]:
        assert 'id="drift-data-v1"' in Path(sys.argv[1]).read_text()
        print("Drift UI passed seven widths, event jumps, controls, scores and failures")
    elif sys.argv[2:] == ["insight"]:
        assert 'id="insight-data-v1"' in Path(sys.argv[1]).read_text()
        print("Insight UI passed seven widths, both puzzles, memory recall, wins and failures")
    elif sys.argv[2:] == ["maze"]:
        assert 'id="maze"' in Path(sys.argv[1]).read_text()
        print("Maze UI passed seven widths, pickups, enemy markers, ending and delayed controls")
    elif sys.argv[2:] == ["compass"]:
        assert 'id="compass"' in Path(sys.argv[1]).read_text()
        print("Compass UI passed seven widths, paired input probes, goal selection and grid routes")
    elif sys.argv[2:] == ["scout"]:
        assert 'id="scout"' in Path(sys.argv[1]).read_text()
        print("Scout UI passed seven widths, both courts, probes, overlays and palette switch")
    elif sys.argv[2:] == ["rally"]:
        assert 'id="rally"' in Path(sys.argv[1]).read_text()
        print("Rally UI passed seven widths, both courts, mirrored scores and reversible seeking")
    elif sys.argv[2:] == ["tracker"]:
        assert 'id="tracker"' in Path(sys.argv[1]).read_text()
        print("Tracker UI passed seven widths, 21 records, both axes, overlays and aligned idle controls")
    elif sys.argv[2:] == ["homebrew"]:
        assert 'id="pressed"' in Path(sys.argv[1]).read_text()
        print("Homebrew UI passed seven widths, seventeen selections and delayed pixel comparison")
    elif sys.argv[2:] == ["prism"]:
        assert 'id="prism"' in Path(sys.argv[1]).read_text()
        print("Prism UI passed: seven widths, five replay pairs, diagnostic stages and seventeen conditions")
    elif sys.argv[2:] == ["pivot"]:
        assert 'id="pivot"' in Path(sys.argv[1]).read_text()
        print("Pivot UI passed: seven widths, thirteen conditions, fork inputs, aligned frames and profiles")
    elif sys.argv[2:] == ["horizon"]:
        assert 'id="horizon"' in Path(sys.argv[1]).read_text()
        print("Horizon UI passed: seven widths, nine conditions, real replay frames, stages and budgets")
    elif sys.argv[2:] == ["crosscheck"]:
        assert 'id="crosscheck"' in Path(sys.argv[1]).read_text()
        print("Crosscheck UI passed: seven widths, fork frames, six scopes, budgets and all conditions")
    elif sys.argv[2:] == ["context"]:
        assert 'id="context-study"' in Path(sys.argv[1]).read_text()
        print("Context UI passed: seven widths, aligned video, 224 variants, four conditions and ambiguity")
    elif sys.argv[2:] == ["fusion"]:
        assert 'id="fusion"' in Path(sys.argv[1]).read_text()
        print("Fusion UI passed: seven widths, six routes, controls, interventions and group totals")
    elif sys.argv[2:] == ["regions"]:
        assert 'id="regions"' in Path(sys.argv[1]).read_text()
        print("Regions UI passed: seven widths, three games, six renderings, costs and missed lamp")
    elif sys.argv[2:] == ["beacon"]:
        assert 'id="beacon"' in Path(sys.argv[1]).read_text()
        print("Beacon UI passed: seven widths, two PNGs, overlays, filters, costs and controls")
    elif sys.argv[2:] == ["stride"]:
        assert 'id="stride"' in Path(sys.argv[1]).read_text()
        print("Stride UI passed: seven widths, four cohorts, budget, map, milestones and controls")
    elif sys.argv[2:] == ["recall"]:
        assert 'id="recall"' in Path(sys.argv[1]).read_text()
        print("Recall UI passed: seven widths, 33 phases, recovery costs and PNG controls")
    elif sys.argv[2:] == ["rewind"]:
        assert 'id="rewind"' in Path(sys.argv[1]).read_text()
        print("Rewind UI passed: seven widths, seven cases, costs, branches, terminal and controls")
    elif sys.argv[2:] == ["weave"]:
        assert 'id="weave"' in Path(sys.argv[1]).read_text()
        print("Weave UI passed: seven widths, frames, switches, trap, controls and 252 choices")
    elif sys.argv[2:] == ["tempo"]:
        assert 'id="tempo"' in Path(sys.argv[1]).read_text()
        print("Tempo UI passed: seven widths, 28 runs, segment and response checks")
    elif sys.argv[2:] == ["chords"]:
        assert 'id="chords"' in Path(sys.argv[1]).read_text()
        print("Duet UI passed: seven widths, four traces, lag highlight, false goal and replay")
    elif sys.argv[2:] == ["learn"]:
        assert 'id="learn"' in Path(sys.argv[1]).read_text()
        print("Learning UI passed: seven widths, contrasts, state selection, verified routes")
    elif sys.argv[2:] == ["plans"]:
        assert 'id="plans"' in Path(sys.argv[1]).read_text()
        print("Planning UI passed: seven widths, ranking, menus, key targets, route replay")
    elif sys.argv[2:] == ["survey"]:
        assert 'id="survey"' in Path(sys.argv[1]).read_text()
        print("Survey UI passed: seven widths, interactive transitions, graph and playback")
    elif sys.argv[2:] == ["quest"]:
        assert 'id="quest"' in Path(sys.argv[1]).read_text()
        print("Quest UI passed: 7 widths, live frame events, route selection, verified finish")
    elif sys.argv[2:] == ["cpu"]:
        assert '"cpu":' in Path(sys.argv[1]).read_text()
        print("CPU UI passed: 7 widths, action selection, timing and player isolation")
    elif sys.argv[2:] == ["studio"]:
        assert 'id="roster"' in Path(sys.argv[1]).read_text()
        print("Studio UI passed: seven viewports, frame seeking, observations, switching and PCM")
    elif len(sys.argv) > 2:
        print("League UI passed: seven viewports, group results, round selection and RAM changes")
    else:
        print("Chrome passed: 7 viewports, actual PNG, frame seeking, keyboard, play and pause")
