#!/usr/bin/env python3
"""test_kakao.py — javis_kakao.py 시험 (TICKET=kakao-cysr-0102 · 카톡 없이 돈다 · 맥이 아니어도 돈다).

Bundle = 여러 것을 한 번에 보내고 올라간 것을 가리는 일(우리 산 도구의 견본을 그대로 옮김 · 줄의 꼴 = 2027-01-02 맥 실측).
Text = 글 한 통 · Sheet = 「열기」 시트에서 사본을 고르는 일 · Copies = 사본 만들고 치우기 · Verbs = check · plan · send · result · cancel.
방 이름 · 글 · 파일 이름은 모두 지어낸 것.
"""
import contextlib, importlib.util, io, json, os, shutil, signal, subprocess, sys, tempfile, time, types, unittest, unittest.mock
HERE = os.path.dirname(os.path.abspath(__file__)); T = os.environ.get("KK_MODULE") or os.path.join(os.path.dirname(HERE), "javis_kakao.py")
s = importlib.util.spec_from_file_location("kk", T); M = importlib.util.module_from_spec(s); s.loader.exec_module(M)
ME = "가짜 나"; REAL = M.Room; STATE = tempfile.mkdtemp(); os.environ["CYS_KAKAO_STATE"] = STATE; os.environ["CYS_KAKAO_LOCK"] = STATE + "/lock"
class Left(list): pass      # 남이 보낸 줄
class Odd(list): pass       # 어느 쪽인지 못 읽는 줄
S,A,I='AXStaticText','AXTextArea','AXImage'; B=('단추','공유'); K=('단추','이모티콘')      # K = 시험이 이모티콘 줄을 알아보는 표(도구에는 안 보임)
#     # 다 올라간 줄에만 있는 단추
def doc(n,tm='10:00',size='6 bytes'): return [(S,n),(S,'유효기간: ~2027. 1. 15.'),(S,'용량: '+size),B]+([(S,tm)] if tm else [])
def pic(tm='10:00'): return [(I,''),B]+([(S,tm)] if tm else [])
def up(n): return [(I,'')] if n.endswith('.png') else [(S,n),(S,'업로드 중'),(S,'용량: 116.0/238.4MB')]      # 올라가는 중 · 그림 줄에는 아무 글도 없음
def bad(n): return ([(I,'')] if n.endswith('.png') else [(S,n)])+[(S,'업로드 실패')]+([] if n.endswith('.png') else [(S,'용량: 6 bytes')])
def text_row(t='글글'): return [(I,''),(A,t),(S,'10:00')]      # 글 줄에도 그림 칸이 있음
def low(x): return B not in x and not any(r==A for r,_ in x) and K not in x and bool(x)
def put(L,x):
    """카톡의 차례: 끝난 줄과 글은 올라가는 줄 · 실패한 줄의 위로."""
    i=len(L)
    while not low(x) and i>0 and low(L[i-1]): i-=1
    L.insert(i,x)
def done(w,n,room=ME,last=False):
    L=w.rooms[room]; i=(max if last else min)(i for i,x in enumerate(L) if x==up(n)); L.pop(i); put(L,pic('') if n.endswith('.png') else doc(n,tm=''))
class World:
    """방마다 줄들 · 파일을 누르면 show(이름) 이 정한 줄이 생김 · later = 시각이 되면 줄을 바꿈"""
    def __init__(w): w.now=0; w.rooms={}; w.pressed=[]; w.show=lambda n:pic() if n.endswith('.png') or n.endswith('.mp4') else doc(n); w.fail={}; w.text={}; w.opens=[]; w.closed=[]; w.staged=[]; w.left=[]; w.later=[]; w.stop={}; w.old={}; w.was=set(); w.hands=99

def finish(rooms,rc_note):
    """산 도구와 같은 말로 — ITEM 줄과 RESULT 줄. 결과를 읽는 눈이 같아야 같은 답인지 견줄 수 있다."""
    al=[(i,j,x) for i,(_,its) in enumerate(rooms,1) for j,x in enumerate(its,1)]; n=len(al); k=sum(x.state=='OK' for *_,x in al)
    for i,j,x in al: print('ITEM %d.%d %s %s %s'%(i,j,x.state,x.name,x.why))
    for s,rc,w in (('UNKNOWN',4,'UNKNOWN'),('FAILED',5,'UPLOAD_FAILED'),('NOT_SENT',2,'STOPPED')):
        h=[x for *_,x in al if x.state==s]
        if h and s=='NOT_SENT':
            z=[x for x in h if x.why.startswith(M.WAITS)]
            if z: rc,w,h=3,'TIMEOUT',z
        if h: print('RESULT=%s %d/%d %s'%(w,k,n,h[0].why if s=='NOT_SENT' else h[0].name+' '+h[0].why)); return rc
    print('RESULT=SENT_ALL %d/%d'%(k,n)); return 0
def item(kind,path): return M.Item(kind,path,M._hash(path),os.path.getsize(path))
def go(w,*a,files=('a.pdf','b.png','c.mp4','d.pdf','e.png'),wait=10):
    d=tempfile.mkdtemp(); rooms=[]; cur=None; it=iter(a)
    for f in tuple(files)+('t.txt','u.txt'):
        with open(d+'/'+f,'w',encoding='utf-8') as h: h.write('글글')
    for x in it:
        if x=='--': cur=None
        elif cur is None: cur=(x,[]); rooms.append(cur)
        elif x=='--text': cur[1].append(item('text',d+'/'+next(it)))
        else: cur[1].append(item('video' if x.endswith(M.VIDEO) else 'image' if x.endswith(M.MEDIA) else 'file',d+'/'+x))
    class App:
        pid=7
        def __init__(s): s.app='app'
        def open(s,n):
            if n in w.stop:
                why=w.stop[n](w) if callable(w.stop[n]) else w.stop[n]
                if why: raise M.Stop(why)
            w.opens.append(n); w.rooms.setdefault(n,[x[:] if type(x) is list else x for x in w.old.get(n,[pic(),doc('옛.pdf')])]); return n in w.was
        def titles(s): return list(w.was)
        def close(s,n): w.closed.append(n); return 1
    class Room(REAL):
        def __init__(s,app,n): s.n=n; s.floor=s.first=0; s.old=[]; s.mine=False
        def lines(s): return w.rooms[s.n]
    def text(r,msg):
        M.PRESSED.update(yes=False,wrote=False); e=w.text.get('t.txt')
        if e: raise e
        w.pressed.append((r.n,'글')); put(w.rooms[r.n],text_row())
    def send_file(r,x):
        M.PRESSED.update(yes=False,wrote=False); n=x.name; e=w.fail.get(n)
        if e and getattr(w,'onfail',None): w.onfail()
        if isinstance(e,(M.Stop,OSError,ValueError)): raise e
        k=r.filled(); w.pressed.append((r.n,n)); M.PRESSED['yes']=True
        if e: raise e
        z=w.show(n)
        if z is not None: put(w.rooms[r.n],z)
        M.landed(r,x,k,600); w.now+=5
    def sl(x):
        w.now+=x
        for t,f in list(w.later):
            if w.now>=t: w.later.remove((t,f)); f(w)
    fake=dict(cells=lambda x,d=7:[c for c in x if c[0]!='단추'],shared=lambda x:B in x,side=lambda x,n:'남' if isinstance(x,Left) else None if isinstance(x,Odd) else '나',hands=lambda:w.hands(w) if callable(w.hands) else w.hands,
        Kakao=App,Room=Room,send_text=text,send_file=send_file,stage=lambda x:(w.staged.append(x.name),{'name':x.name})[1] if x.name not in getattr(w,'nostage',()) else {}['x'],unstage=lambda c:(w.left.append(c['name']),True)[1],now_min=lambda:600,clock=lambda:w.now,sleep=sl,CUT={'cut':False,'ask':lambda:False})
    o=io.StringIO()
    try:
        with patched(fake), contextlib.redirect_stdout(o): M.run(rooms,wait_min=wait); rc=finish(rooms,'')
    finally: shutil.rmtree(d)
    return rc,o.getvalue()
@contextlib.contextmanager
def patched(d):
    old={k:getattr(M,k) for k in d}
    for k,v in d.items(): setattr(M,k,v)
    try: yield
    finally:
        for k,v in old.items(): setattr(M,k,v)
class Bundle(unittest.TestCase):
    def last(s,o): return o.strip().splitlines()[-1]
    def test_three_at_once(s):
        w=World(); rc,o=go(w,ME,'--text','t.txt','b.png','a.pdf'); s.assertEqual(rc,0,o); s.assertIn('SENT_ALL 3/3',s.last(o)); s.assertEqual([x for _,x in w.pressed],['글','b.png','a.pdf']); s.assertEqual(w.closed,[ME]); s.assertLess(w.now,60)
    def test_image_not_ok_before_40(s): w=World(); go(w,ME,'b.png'); s.assertGreaterEqual(w.now,40)
    def test_image_turns_failed_at_30(s):
        w=World(); w.later=[(30,lambda w:w.rooms[ME].__setitem__(-1,[(I,''),(S,'업로드 실패')]))]; rc,o=go(w,ME,'b.png'); s.assertEqual(rc,5,o); s.assertIn('UPLOAD_FAILED 0/1 b.png',s.last(o)); s.assertEqual(w.closed,[])
    def test_second_doc_failed_first_ok(s):
        w=World(); w.show=lambda n:doc(n) if n=='a.pdf' else [(S,n),(S,'업로드 실패')]; rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual(rc,5,o); s.assertIn('ITEM 1.1 OK',o); s.assertIn('ITEM 1.2 FAILED',o); s.assertIn('1/2 d.pdf',s.last(o))
    def test_missing_image_row_is_unknown_not_shifted(s):
        """그림 둘을 눌렀는데 줄은 하나 → 어느 것인지 모르므로 둘 다 모름."""
        w=World(); n=[0]
        def show(x): n[0]+=1; return pic() if n[0]==1 else None
        w.show=show; rc,o=go(w,ME,'b.png','e.png'); s.assertEqual(rc,4,o); s.assertEqual(o.count('UNKNOWN b.png')+o.count('UNKNOWN e.png')>=2,True)
    def test_orphan_failure_blocks_ok(s): w=World(); w.show=lambda n:None; w.later=[(10,lambda w:w.rooms[ME].append([(S,'업로드 실패')]))]; rc,o=go(w,ME,'a.pdf'); s.assertEqual(rc,4,o); s.assertIn('누구 것인지',o)
    def test_no_row_unknown(s): w=World(); w.show=lambda n:None; rc,o=go(w,ME,'a.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN 0/1',s.last(o)); s.assertEqual(w.left,[])
    def test_stop_before_press_rest_not_sent(s):
        w=World(); w.fail={'b.png':M.Stop('draft_present')}; rc,o=go(w,ME,'a.pdf','b.png','d.pdf'); s.assertEqual(rc,2,o); s.assertIn('STOPPED 1/3 draft_present',s.last(o)); s.assertEqual([x for _,x in w.pressed],['a.pdf']); s.assertIn('NOT_SENT d.pdf',o)
    def test_unknown_press_rest_not_sent(s):
        w=World(); w.fail={'a.pdf':M.Unknown('열기 뒤 못 봄')}; rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual(rc,4,o); s.assertEqual([x for _,x in w.pressed],['a.pdf']); s.assertIn('NOT_SENT d.pdf',o)
    def test_text_unknown_stops_room(s): w=World(); w.text={'t.txt':M.Unknown('안 보임')}; rc,o=go(w,ME,'--text','t.txt','a.pdf'); s.assertEqual(rc,4,o); s.assertEqual(w.pressed,[])
    def test_killed_while_pressing_unknown(s): w=World(); w.fail={'a.pdf':M.Cut('k')}; rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN a.pdf',o)
    def test_two_rooms_second_not_waiting(s):
        w=World(); rc,o=go(w,'방1','a.pdf','--','방2','d.pdf'); s.assertEqual(rc,0,o); s.assertEqual(w.pressed,[('방1','a.pdf'),('방2','d.pdf')]); s.assertEqual(w.closed,['방1','방2']); s.assertLess(w.now,40)
    def test_first_room_stops_second_goes_on(s):
        w=World(); w.stop={'방1':'room_name_count=2'}; rc,o=go(w,'방1','a.pdf','--','방2','d.pdf'); s.assertEqual(rc,2,o); s.assertEqual(w.pressed,[('방2','d.pdf')]); s.assertIn('1/2 room_name_count=2',s.last(o))
    def test_failed_and_unknown_says_unknown(s): w=World(); w.show=lambda n:[(S,n),(S,'업로드 실패')] if n=='a.pdf' else None; rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN 0/2 d.pdf',s.last(o))
    def test_file_tool_stop_keeps_first_room(s):
        """둘째 방의 파일이 누르기 앞에 멈춤(그 방만 멈춤) → 첫 방은 확인까지 · 둘째는 안 나감."""
        w=World(); w.fail={'d.pdf':M.Stop('draft_present')}; rc,o=go(w,'방1','a.pdf','--','방2','d.pdf'); s.assertEqual(rc,2,o); s.assertIn('ITEM 1.1 OK',o); s.assertIn('ITEM 2.1 NOT_SENT d.pdf draft_present',o)
    def test_typing_and_closed_waits(s): w=World(); w.hands=lambda w:99 if w.now>=30 else .1; rc,o=go(w,ME,'a.pdf'); s.assertEqual(rc,0,o); s.assertGreaterEqual(w.now,50)
    def test_typing_and_closed_times_out(s): w=World(); w.hands=.1; rc,o=go(w,ME,'a.pdf',wait=1); s.assertEqual((rc,w.pressed,w.opens),(3,[],[]),o); s.assertIn('TIMEOUT 0/1 person_typing',s.last(o))
    def test_typing_but_open_sends_now(s): w=World(); w.was={ME}; w.hands=.1; rc,o=go(w,ME,'a.pdf'); s.assertEqual(rc,0,o); s.assertLess(w.now,30)
    def test_cut_while_picking_stops_everything(s):
        """파일을 고르는 중에 끊김 → 파일 도구가 시트를 닫고 Stop 으로 돌려줌 → 그것은 안 나감 · 다음 방으로 안 감 · 바로 끝냄."""
        w=World()
        class E(M.Stop): pass
        real=E('killed'); w.fail={'d.pdf':real}; w.onfail=lambda:M.CUT.update(cut=True)
        rc,o=go(w,'방1','a.pdf','d.pdf','--','방2','b.png'); s.assertEqual([x for _,x in w.pressed],['a.pdf'],o); s.assertIn('NOT_SENT d.pdf',o); s.assertIn('NOT_SENT b.png',o); s.assertLess(w.now,20); s.assertEqual(rc,4)
    def test_slow_kakao_asked_again(s):
        """맥이 바빠 카톡이 답을 못 함 = 누르기 앞 → 다시 물음 · 1분이 넘으면 안 보냄."""
        w=World(); w.stop={ME:lambda w:'front_unknown' if w.now<20 else ''}; rc,o=go(w,ME,'a.pdf'); s.assertEqual((rc,[x for _,x in w.pressed]),(0,['a.pdf']),o)
        w=World(); w.stop={ME:lambda w:'front_unknown'}; rc,o=go(w,ME,'a.pdf'); s.assertEqual((rc,w.pressed),(2,[]),o); s.assertIn('STOPPED 0/1 front_unknown',s.last(o)); s.assertTrue(55<=w.now<=70,w.now)
    def test_uploading_is_never_ok(s):
        """올라가는 큰 파일과 그 뒤에서 차례를 기다리는 그림(아무 글도 없는 줄)은 「올라감」 이 아님 · 다 올라가면 그때 OK(같은 분이라 시각이 없어도)."""
        w=World(); w.show=up; rc,o=go(w,ME,'a.pdf','b.png','d.pdf','--text','t.txt'); s.assertEqual(rc,4,o); s.assertEqual([x for x in o.splitlines() if x.startswith('ITEM') and ' OK ' in x],['ITEM 1.4 OK t.txt 방 끝 줄에서 봄'],o)
        w=World(); w.show=up; w.later=[(70,lambda w:done(w,'a.pdf')),(75,lambda w:done(w,'b.png')),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'a.pdf','b.png','d.pdf','--text','t.txt'); s.assertEqual(rc,0,o); s.assertGreaterEqual(w.now,90)
    def test_old_failed_row_at_bottom(s):
        """방 맨 아래에 옛 실패 줄이 남아 있음(2일 00:03 산 도구가 여기서 거짓 실패) → 같은 파일을 다시 보내 올라가면 OK · 또 실패하면 FAILED · 그림도."""
        for n in ('a.pdf','b.png'):
            w=World(); w.old={ME:[pic(),bad(n)]}; rc,o=go(w,ME,n,'d.pdf'); s.assertEqual(rc,0,o)
            w=World(); w.old={ME:[pic(),bad(n)]}; w.show=lambda x:bad(x) if x==n else doc(x); rc,o=go(w,ME,n,'d.pdf'); s.assertEqual(rc,5,o); s.assertIn('ITEM 1.1 FAILED',o); s.assertIn('ITEM 1.2 OK',o)
            w=World(); w.old={ME:[pic(),bad(n)]}; w.show=lambda x:None; rc,o=go(w,ME,n); s.assertEqual(rc,4,o)
        w=World(); w.old={ME:[pic(),bad('남은것.zip')]}; rc,o=go(w,ME,'b.png','a.pdf'); s.assertEqual(rc,0,o)
    def test_person_uploading_first(s):
        """사람이 보내던 그림이나 파일이 아직 올라가는 중 → 누르지 않고 기다림(그 그림이 끝난 것을 우리 것으로 세지 않게 · codex) · 끝나면 보냄."""
        for n in ('딴것.png','딴것.zip'):
            w=World(); w.old={ME:[pic(),up(n)]}; w.show=lambda x:None; w.later=[(30,lambda w,n=n:done(w,n))]; rc,o=go(w,ME,'b.png'); s.assertEqual(rc,4,o); s.assertNotIn(' OK ',o)
            w=World(); w.old={ME:[pic(),up(n)]}; w.later=[(30,lambda w,n=n:done(w,n))]; rc,o=go(w,ME,'b.png'); s.assertEqual(rc,0,o); s.assertGreaterEqual(w.now,70)
            w=World(); w.old={ME:[pic(),up(n)]}; rc,o=go(w,ME,'b.png',wait=1); s.assertEqual((rc,w.pressed),(3,[]),o); s.assertIn('TIMEOUT 0/1 upload_in_progress',s.last(o))
    def test_one_of_two_pictures_failed(s):
        """실패한 그림은 아래로 내려가 차례가 어긋남 → 어느 것인지 말하지 않음 · 둘 다 실패면 둘 다 FAILED · 첫째가 올라간 것을 본 뒤에 실패가 생겨도 단정하지 않음(Fable)."""
        w=World(); w.show=up; w.later=[(12,lambda w:(w.rooms[ME].__setitem__(-2,bad('b.png')),done(w,'e.png')))]; rc,o=go(w,ME,'b.png','e.png'); s.assertEqual(rc,4,o); s.assertNotIn(' OK ',o); s.assertNotIn(' FAILED ',o); s.assertLess(w.now,70)
        w=World(); w.show=lambda n:bad(n) if n=='b.png' else pic(); rc,o=go(w,ME,'b.png','e.png','g.png',files=('b.png','e.png','g.png')); s.assertEqual(rc,4,o); s.assertIn('ITEM 1.1 FAILED b.png',o); s.assertNotIn(' OK ',o)      # 둘째를 누르기 앞에 첫째의 실패를 봄
        w=World(); w.show=bad; rc,o=go(w,ME,'b.png','e.png'); s.assertEqual(rc,5,o); s.assertEqual(o.count(' FAILED '),2,o)
        w=World(); w.show=lambda n:pic() if n=='b.png' else up(n); w.later=[(60,lambda w:w.rooms[ME].__setitem__(-1,bad('e.png')))]; rc,o=go(w,ME,'b.png','e.png'); s.assertEqual(rc,4,o); s.assertNotIn(' OK ',o); s.assertNotIn(' FAILED ',o)      # 어느 쪽이 실패한 것인지 줄로는 모름
    def test_ok_turns_failed_while_others_wait(s):
        w=World(); w.show=lambda n:up(n) if n=='d.pdf' else doc(n); w.later=[(50,lambda w:w.rooms[ME].__setitem__(2,bad('a.pdf'))),(80,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual(rc,5,o); s.assertIn('ITEM 1.1 FAILED',o)
    def test_stopped_zero_means_nothing_pressed(s):
        """영수증 처리기는 「STOPPED 0/」 과 「TIMEOUT 0/」 이면 스스로 다시 보냄 → 그 말은 하나도 안 눌렀을 때만."""
        for show in (lambda n:None,bad,up):
            for second in (M.Stop('draft_present'),M.Stop('folder_row=0'),M.Stop('kakao_in_front'),M.Unknown('x'),M.Cut('k')):
                w=World(); w.show=show; w.fail={'d.pdf':second}; rc,o=go(w,ME,'a.pdf','d.pdf',wait=1); s.assertTrue(w.pressed); s.assertNotRegex(s.last(o),r'RESULT=(STOPPED|TIMEOUT) 0/'); s.assertIn(rc,(4,5))
    def test_reason_from_the_room_that_timed_out(s):
        w=World(); w.stop={'방1':'room_name_count=2','방2':'kakao_in_front'}; rc,o=go(w,'방1','a.pdf','--','방2','d.pdf',wait=1); s.assertEqual(rc,3,o); s.assertIn('TIMEOUT 0/2 kakao_in_front',s.last(o))
    def test_failed_sinks_below(s):
        """첫 파일이 도중에 실패 → 실패 줄이 아래로 내려가고 둘째가 그 위에 끝남(2일 00:02 실측)."""
        w=World(); w.show=lambda n:bad(n) if n=='a.pdf' else doc(n,tm=''); rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual(rc,5,o); s.assertIn('ITEM 1.1 FAILED',o); s.assertIn('ITEM 1.2 OK',o)
    def test_text_row_is_not_a_picture(s): w=World(); rc,o=go(w,ME,'b.png','--text','t.txt','e.png'); s.assertEqual(rc,0,o)
    def test_late_upload_watched_after_done(s):
        """큰 파일에 밀려 늦게 올라간 그림: 누른 지 40초가 넘었어도 다 올라간 꼴을 본 뒤 10초는 더 봄 → 그사이 실패로 바뀌면 FAILED."""
        w=World(); w.show=up; w.later=[(60,lambda w:(done(w,'a.pdf'),done(w,'b.png'))),(67,lambda w:w.rooms[ME].__setitem__(-1,bad('b.png')))]; rc,o=go(w,ME,'a.pdf','b.png'); s.assertEqual(rc,5,o); s.assertIn('ITEM 1.1 OK',o); s.assertIn('ITEM 1.2 FAILED',o)
    def test_my_sticker_at_the_end_does_not_block(s):
        """방의 끝이 내가 보낸 이모티콘(그림 칸 · 시각 · 공유 단추 없음) → 올라가는 그림으로 보고 기다리지 않음(Fable)."""
        w=World(); w.old={ME:[pic(),[(I,''),K,(S,'09:10')]]}; rc,o=go(w,ME,'b.png','a.pdf'); s.assertEqual(rc,0,o); s.assertLess(w.now,70)
    def test_error_in_one_room_leaves_others(s):
        """둘째 방에서 뜻밖의 오류(누르기 앞) → 첫 방은 끝까지 확인 · 둘째는 안 나감 · 셋째는 이어 감(Fable)."""
        w=World(); w.fail={'d.pdf':ValueError('x')}; rc,o=go(w,'방1','a.pdf','--','방2','d.pdf','--','방3','b.png'); s.assertEqual(rc,2,o); s.assertIn('ITEM 1.1 OK',o); s.assertIn('ITEM 2.1 NOT_SENT',o); s.assertIn('ITEM 3.1 OK',o)
    def test_rows_unreadable_asked_again(s):
        w=World(); n=[0]
        def f(): n[0]+=1; return OSError('방 줄을 못 읽음') if n[0]<4 else None
        class F(dict):
            def get(d,k): return f()
        w.fail=F(); rc,o=go(w,ME,'a.pdf'); s.assertEqual((rc,len(w.pressed)),(0,1),o)
        w=World(); w.fail={'a.pdf':OSError('x')}; rc,o=go(w,ME,'a.pdf'); s.assertEqual((rc,w.pressed),(2,[]),o); s.assertIn('rows_unreadable',o); s.assertLess(w.now,80)
    def test_text_error_by_pressed_or_not(s):
        for hit,want in ((False,'NOT_SENT'),(True,'UNKNOWN')):
            w=World(); real=ValueError('x')
            class Tx(dict):
                def get(d,k): M.PRESSED['yes']=hit; return real
            w.text=Tx(); rc,o=go(w,ME,'--text','t.txt','a.pdf'); s.assertIn('ITEM 1.1 '+want,o); s.assertEqual(w.pressed,[])
    def test_cut_during_front_stop_presses_no_more(s):
        w=World(); w.fail={'a.pdf':M.Stop('kakao_in_front 시트 정리 오류 Cut')}; w.onfail=lambda:M.CUT.update(cut=True); rc,o=go(w,ME,'a.pdf','d.pdf'); s.assertEqual((rc,w.pressed),(2,[]),o); s.assertLess(w.now,5)
    def test_ok_taken_back_when_one_fails_later(s):
        """그림 둘이 OK 가 된 뒤 하나가 실패(어느 것인지 줄로 안 가려짐) → 둘 다 「올라감」 을 거둠(codex 재검토)."""
        w=World(); w.show=lambda n:up(n) if n=='d.pdf' else pic(); w.later=[(70,lambda w:w.rooms[ME].append(bad('x.png')) or w.rooms[ME].remove(pic())),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','e.png','d.pdf'); s.assertEqual(rc,4,o); s.assertNotIn('OK b.png',o); s.assertNotIn('OK e.png',o); s.assertIn('ITEM 1.3 OK',o)
    def test_ok_taken_back_even_if_person_adds_picture(s):
        """그림이 OK 가 된 뒤 실패하고, 사람이 같은 방에 그림을 올려 줄 수가 안 맞음 → 그래도 거둠(codex 셋째). 사람의 그림만 늘었으면 OK 그대로."""
        w=World(); w.show=lambda n:up(n) if n=='d.pdf' else pic(); w.later=[(70,lambda w:(w.rooms[ME].remove(pic()),w.rooms[ME].append(bad('x.png')),put(w.rooms[ME],pic()))),(90,lambda w:done(w,'d.pdf'))]; w.old={ME:[doc('옛.pdf')]}; rc,o=go(w,ME,'b.png','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('ITEM 1.1 UNKNOWN',o)
        w=World(); w.show=lambda n:up(n) if n=='d.pdf' else pic(); w.later=[(70,lambda w:put(w.rooms[ME],pic())),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','d.pdf'); s.assertEqual(rc,0,o)
    def test_last_look(s):
        """끝에 다시 보기: 아는 실패 줄을 사람이 지우고 다른 그림이 뒤에 실패 → 거둠 · 줄을 잠깐 못 읽으면 다시 · 10초 넘게 못 읽으면 모름(codex 넷째)."""
        w=World(); w.old={ME:[doc('옛.pdf')]}; w.show=lambda n:bad(n) if n=='b.png' else up(n) if n=='d.pdf' else pic()
        w.later=[(80,lambda w:w.rooms[ME].remove(pic())),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','e.png','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN e.png',o); s.assertIn('FAILED b.png',o)
        for secs,want in ((4,0),(60,4)):
            w=World(); n=[None]; import sys
            def fr(r,k0,names,real=REAL.fresh):
                if sys._getframe(1).f_code.co_name=='again':      # 끝에 다시 볼 때만 못 읽음
                    n[0]=w.now if n[0] is None else n[0]
                    if w.now<n[0]+secs: raise OSError('x')
                return real(r,k0,names)
            old=REAL.fresh; REAL.fresh=fr
            try: rc,o=go(w,ME,'a.pdf','b.png')
            finally: REAL.fresh=old
            s.assertEqual(rc in (0,),want==0,o)
    def test_last_look_named_video_does_not_hide(s):
        """이름이 보이는 영상이 함께 있어도, 앞 그림의 실패 줄이 지워지고 뒤 그림이 실패한 것을 가리지 않음(codex 다섯째)."""
        w=World(); w.old={ME:[doc('옛.pdf')]}; w.show=lambda n:bad(n) if n=='b.png' else doc(n) if n=='c.mp4' else up(n) if n=='d.pdf' else pic()
        w.later=[(80,lambda w:w.rooms[ME].remove(pic())),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','e.png','c.mp4','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN e.png',o); s.assertIn('OK c.mp4',o)
    def test_last_look_each_rule_alone(s):
        """가 = 실패 줄 없이 그림 줄만 사라짐 → 모름. 나 = 앞 그림의 실패 줄을 사람이 지웠고 뒤 그림 줄은 그대로 → 그래도 모름(어느 것이 실패였는지 줄로는 모르므로)."""
        w=World(); w.old={ME:[doc('옛.pdf')]}; w.show=lambda n:up(n) if n=='d.pdf' else pic(); w.later=[(80,lambda w:w.rooms[ME].remove(pic())),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN b.png',o)
        w=World(); w.old={ME:[doc('옛.pdf')]}; w.show=lambda n:up(n) if n=='d.pdf' else pic(); w.later=[(80,lambda w:(w.rooms[ME].remove(pic()),put(w.rooms[ME],[(I,'')]+doc('사람것.mp4')))),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('UNKNOWN b.png',o)      # 사람이 올린 영상 줄(작은 그림 붙음)을 우리 그림으로 세지 않음(codex 여섯째)
        w=World(); w.old={ME:[doc('옛.pdf')]}; w.show=lambda n:bad(n) if n=='b.png' else up(n) if n=='d.pdf' else pic(); w.later=[(80,lambda w:w.rooms[ME].remove(bad('b.png'))),(90,lambda w:done(w,'d.pdf'))]; rc,o=go(w,ME,'b.png','e.png','d.pdf'); s.assertEqual(rc,4,o); s.assertIn('FAILED b.png',o); s.assertIn('UNKNOWN e.png',o)
    def test_cut_during_last_look(s):
        """끝에 다시 보는 중에 끊김 → 못 마친 방의 파일은 「올라감」 이라 하지 않음 · 글은 그대로."""
        import sys
        for how in ('cut','flag'):
            w=World()
            def fr(r,k0,names,real=REAL.fresh):
                if sys._getframe(1).f_code.co_name=='again':
                    M.CUT['cut']=True
                    if how=='cut': raise M.Cut('k')
                    raise OSError('x')
                return real(r,k0,names)
            old=REAL.fresh; REAL.fresh=fr
            try: rc,o=go(w,ME,'--text','t.txt','a.pdf')
            finally: REAL.fresh=old
            s.assertEqual(rc,4,o); s.assertIn('ITEM 1.1 OK',o); s.assertIn('UNKNOWN a.pdf',o)
    def test_unreadable_rows_restart_watch(s):
        w=World(); w.show=up; w.later=[(40,lambda w:done(w,'a.pdf')),(60,lambda w:w.rooms[ME].__setitem__(-1,bad('a.pdf')))]; real=M.judge_room; n=[0]
        def j(its,r):
            if 42<=w.now<=55: raise OSError('x')
            return real(its,r)
        M.judge_room=j
        try: rc,o=go(w,ME,'a.pdf')
        finally: M.judge_room=real
        s.assertEqual(rc,5,o)
    def test_gap_in_sight_restarts_watch(s):
        """다 올라간 꼴이 잠깐 보이다 사라졌다 다시 보임 → 10초를 처음부터."""
        w=World(); w.show=up; w.later=[(40,lambda w:done(w,'a.pdf')),(43,lambda w:w.rooms[ME].pop()),(60,lambda w:put(w.rooms[ME],doc('a.pdf'))),(66,lambda w:w.rooms[ME].__setitem__(-1,bad('a.pdf')))]; rc,o=go(w,ME,'a.pdf'); s.assertEqual(rc,5,o)
    def test_unreadable_during_sheet_asked_again(s):
        for why in ('error OSError','rows_unreadable'):
            w=World(); n=[0]
            class F(dict):
                def get(d,k): n[0]+=1; return M.Stop(why) if n[0]<4 else None
            w.fail=F(); rc,o=go(w,ME,'a.pdf'); s.assertEqual((rc,len(w.pressed)),(0,1),o)
    def test_sticker_above_while_first_still_uploading(s):
        """끝 줄이 내 이모티콘 → 첫 파일을 누르면 시각이 옮겨 가 시각 없는 그림 꼴이 됨 · 첫 파일이 아직 올라가는 중에 그림을 누름 → 이모티콘을 우리 그림으로 세지 않음(Fable)."""
        w=World(); w.old={ME:[doc('옛.pdf'),[(I,''),K,(S,'09:10')]]}
        def show(n):
            if n=='a.pdf': w.rooms[ME][1]=[(I,''),K]
            return up(n)
        w.show=show; w.later=[(40,lambda w:done(w,'a.pdf')),(45,lambda w:done(w,'b.png',last=True))]; rc,o=go(w,ME,'a.pdf','b.png'); s.assertEqual(rc,0,o)
    def test_their_rows_not_mine(s):
        """기다리는 사이 남이 보낸 그림과 같은 이름의 파일은 세지 않음 · 어느 쪽인지 못 읽으면 모름."""
        w=World(); w.show=lambda n:None; w.later=[(6,lambda w:w.rooms[ME].extend([Left(pic()),Left(doc('a.pdf'))]))]; rc,o=go(w,ME,'a.pdf','b.png'); s.assertEqual(rc,4,o); s.assertNotIn(' OK ',o)
        w=World(); w.show=lambda n:Odd(pic()); rc,o=go(w,ME,'b.png'); s.assertEqual(rc,4,o)
    def test_old_rows_not_mine(s): w=World(); w.old={ME:[doc('a.pdf'),pic()]}; w.show=lambda n:None; rc,o=go(w,ME,'a.pdf','b.png'); s.assertEqual(rc,4,o)
    def test_image_shown_as_file_bubble(s): w=World(); w.show=lambda n:doc(n); rc,o=go(w,ME,'c.mp4'); s.assertEqual(rc,0,o)
    def test_was_open_stays(s): w=World(); w.was={ME}; go(w,ME,'a.pdf'); s.assertEqual(w.closed,[])
    def test_front_timeout(s): w=World(); w.fail={'a.pdf':M.Stop('kakao_in_front')}; rc,o=go(w,ME,'a.pdf',wait=1); s.assertEqual(rc,3,o); s.assertIn('TIMEOUT 0/1',s.last(o))
    def test_wrong_size_row_waits(s): w=World(); w.show=lambda n:doc(n,size='9.9MB'); rc,o=go(w,ME,'a.pdf'); s.assertEqual(rc,4,o)


class Halt(unittest.TestCase):
    def test_no_press_after_stop_is_asked(s):
        """첫 것을 누른 뒤 그만두라는 말이 디스크에 남음 → 뒤 것과 다음 방은 안 누른다 · 누른 것은 모름까지만."""
        w, real = World(), M.run
        def run(rooms, **k):
            M.CUT["ask"] = lambda: len(w.pressed) >= 1
            return real(rooms, **k)
        with patched({"run": run}):
            rc, o = go(w, "방1", "a.pdf", "d.pdf", "--", "방2", "b.png")
        s.assertEqual([x for _, x in w.pressed], ["a.pdf"], o)
        s.assertIn("NOT_SENT d.pdf", o)
        s.assertIn("NOT_SENT b.png", o)
        s.assertNotIn("NOT_SENT a.pdf", o)

    def test_after_unknown_says_so(s):
        for bad_ in ("text", "file"):
            w = World()
            if bad_ == "text":
                w.text = {"t.txt": M.Unknown("x")}
                a = ("방1", "--text", "t.txt", "a.pdf")
            else:
                w.fail = {"b.png": M.Unknown("x")}
                a = ("방1", "b.png", "a.pdf")
            rc, o = go(w, *a)
            s.assertIn("NOT_SENT a.pdf after_unknown", o)

    def test_old_press_does_not_stain_next(s):
        """앞의 파일을 누른 뒤 다음 글 파일을 못 읽음 → 그 글은 모름이 아니라 안 나감."""
        w, real = World(), M.run

        def run(rooms, **k):
            rooms[0][1][1].path += "-없음"
            return real(rooms, **k)
        with patched({"run": run}):
            rc, o = go(w, "방1", "a.pdf", "--text", "t.txt")
        s.assertIn("NOT_SENT", o.splitlines()[1])
        s.assertIn("copy_failed", o.splitlines()[1])
        w = World()
        w.nostage = ("d.pdf",)
        rc, o = go(w, "방1", "a.pdf", "d.pdf")
        s.assertIn("ITEM 1.2 NOT_SENT", o)


class E:
    """가짜 접근성 요소."""
    def __init__(s, role, kids=(), **k):
        s.role, s.kids, s.a = role, list(kids), k


NAMES = {"title": "AXTitle", "value": "AXValue", "desc": "AXDescription", "help": "AXHelp", "id": "AXIdentifier", "sub": "AXSubrole",
         "rows": "AXRows", "sel": "AXSelectedRows", "front": "AXFrontmost", "windows": "AXWindows"}


def tree(w):
    """get · read · press … 을 E 나무 위에서 돌게 하는 가짜 손."""
    def read(e, a):
        if w.rc and a == "AXValue" and e is w.inp:
            return w.rc, None
        if a == "AXRole":
            return 0, e.role
        if a == "AXChildren":
            return 0, list(e.kids)
        v = next((e.a.get(k) for k, n in NAMES.items() if n == a), None)
        v = v(w) if callable(v) else v
        return 0, list(v) if isinstance(v, list) else v      # 물을 때마다 새 목록(진짜와 같게)

    def press(e):
        w.log.append(e.a.get("title") or e.a.get("help") or e.a.get("id"))
        f = e.a.get("press")
        return f() if f else 0

    def act(e, a):
        f = e.a.get(a)
        return f() if f else 0

    def set_value(e, v):
        e.a["value"] = v
        if w.on_set:
            w.on_set(v)
        return 0

    def sl(x):
        w.now += x
        if w.tick:
            w.tick()
    return dict(read=read, get=lambda e, a: read(e, a)[1], press=press, act=act, set_value=set_value, equal=lambda a, b: a is b, quick=lambda *a: None,
                set_true=lambda e, a: act(e, "set"), locked=lambda: w.locked, clock=lambda: w.now, sleep=sl, now_min=lambda: 600, hands=lambda: w.idle,
                box=lambda e: e.a.get("box", (0, 100)))


def line(t, x=50):
    """말풍선 하나 · x = 왼쪽 자리(50 = 오른쪽에 붙은 내 것 · 5 = 남의 것)."""
    return E("AXRow", [E("AXCell", [E("AXTextArea", value=t, box=(x, 45))])])


class Win:
    """열린 방 창 하나가 있는 카톡."""
    def __init__(w, name="가짜방", old=("가", "나", "다")):
        w.rc, w.on_set, w.tick, w.now, w.idle, w.locked, w.log, w.front = 0, None, None, 0, 99, False, [], False
        w.works = w.shows = True
        w.inp, w.tb = E("AXTextArea", value=""), E("AXTable")
        w.tb.a["rows"] = [line(x) for x in old]
        w.attach = E("AXButton", help="파일전송 (⌘O)")
        w.win = E("AXWindow", [E("AXScrollArea", [w.tb]), E("AXScrollArea", [w.inp]), E("AXButton", title="전송", press=w.go), w.attach], title=name)
        w.app, w.pid, w.wins, w.after, w.name = E("app", front=lambda _: w.front), 7, [w.win], None, name

    def windows(w, name):
        return [x for x in w.wins if x.a["title"] == name]

    def go(w):
        if w.works:
            t = w.inp.a["value"]
            w.inp.a["value"] = ""
            w.tb.a["rows"].append(line(t if w.shows else "딴 글"))
        if w.after:
            w.after()
        return -25200

    def text(w, msg):
        with patched(tree(w)):
            return M.send_text(M.Room(w, w.name), msg)


class Text(unittest.TestCase):
    def test_sent_and_seen(s):
        w = Win()
        w.text("하나")
        s.assertEqual((w.log, w.inp.a["value"]), (["전송"], ""))

    def test_same_text_as_before_is_counted_anew(s):
        w = Win(old=("가", "하나"))
        w.text("하나")
        w = Win(old=("가", "하나"))
        w.shows = False
        with s.assertRaises(M.Unknown):
            w.text("하나")

    def test_same_words_from_the_other_side(s):
        """우리 글은 안 나갔는데 그때 상대가 같은 말이 든 글을 보냄 → 보냈다고 하지 않는다."""
        for t in ("하나 더 주세요", "하나"):
            w = Win()
            w.shows = False
            w.after = lambda t=t, w=w: w.tb.a["rows"].append(line(t, 5))
            with s.assertRaises(M.Unknown):
                w.text("하나")

    def test_how_kakao_shows_it(s):
        """카톡이 바꿔 보이는 꼴(2027-01-02 맥 실측: 「(하트)」 → 그림 글자 하나 · 나머지는 그대로)."""
        ok = s.assertTrue
        no = s.assertFalse
        ok(M.shown_as("와 \ufffc 와 https://a.b/c?d=1&e=2  \n\n끝", "와 (하트) 와 https://a.b/c?d=1&e=2  \n\n끝"))
        ok(M.shown_as("(하트)", "(하트)"))
        for a, b in (("a bc", "ab c"), ("a b", "a\nb"), ("a  b", "a b")):
            no(M.shown_as(a, b))
        no(M.shown_as("와 \ufffc", "와 하트"))
        no(M.shown_as("하나 둘", "하나"))
        no(M.shown_as("하나", "하나 둘"))
        no(M.shown_as("", ""))
        long_ = "긴 글 (하트) " * 80
        ok(M.shown_as(("긴 글 \ufffc " * 80)[:400] + "…", long_))
        no(M.shown_as("가" * 300 + "…", "가" * 300 + "나" * 300))
        no(M.shown_as("가" * 480 + "다" * 19 + "…", "가" * 480 + "나" * 300))
        ok(M.shown_as("가" * 300 + "나" * 199 + "…", "가" * 300 + "나" * 300))
        no(M.shown_as("긴 글…", long_))
        no(M.shown_as("딴 글 " * 120 + "…", long_))

    def test_marked_rows_are_not_sent(s):
        """우리 글 줄에 「전송 실패」 나 「전송 중」 이 붙어 있음 → 보냈다고 하지 않는다 · 가는 중이다가 표시가 걷히면 보냄."""
        for m in ("전송 실패", "전송 중"):
            w = Win()
            w.after = lambda w=w, m=m: w.tb.a["rows"][-1].kids[0].kids.append(E("AXStaticText", value=m))
            with s.assertRaises(M.Unknown):
                w.text("하나")
        w = Win()
        w.after = lambda: w.tb.a["rows"][-1].kids[0].kids.append(E("AXStaticText", value="전송 중"))
        w.tick = lambda: w.now > 3 and len(w.tb.a["rows"]) > 3 and w.tb.a["rows"][-1].kids[0].kids.__delitem__(slice(1, None))
        w.text("하나")

    def test_dead_button_and_same_words_from_my_phone(s):
        """단추가 안 먹어 우리 글이 입력칸에 그대로인데 휴대전화에서 똑같은 글이 옴 → 모름. 입력칸이 늦게 비면 기다렸다 보냄."""
        w = Win()
        w.works = False
        w.after = lambda: w.tb.a["rows"].append(line("하나"))
        with s.assertRaises(M.Unknown):
            w.text("하나")
        w = Win()
        w.works = False
        w.after = lambda: w.tb.a["rows"].append(line("하나"))
        w.tick = lambda: w.now > 3 and w.inp.a.update(value="")
        w.text("하나")

    def test_same_start_from_my_phone(s):
        """우리 글은 안 나갔는데 내가 휴대전화로 같은 말로 시작하는 글을 보냄 → 보냈다고 하지 않는다."""
        w = Win()
        w.shows = False
        w.after = lambda: w.tb.a["rows"].append(line("하나 그리고 더"))
        with s.assertRaises(M.Unknown):
            w.text("하나")

    def test_cut_between_writing_and_press(s):
        w = Win()
        with patched({"CUT": {"cut": False, "ask": lambda: bool(w.inp.a["value"])}}), s.assertRaises(M.Cut):
            w.text("하나")
        s.assertEqual((w.inp.a["value"], w.log), ("", []))

    def test_old_same_text_any_line(s):
        for k in range(1, 8):
            w = Win(old=["하나"] + ["딴%d" % i for i in range(k)])
            w.shows = False
            with s.assertRaises(M.Unknown):
                w.text("하나")

    def test_long_text_cut_by_kakao(s):
        w, t = Win(), "긴글" * 400
        w.after = lambda: w.tb.a["rows"].__setitem__(-1, line(t[:499] + "…"))
        w.text(t)

    def test_long_text_cut_by_either_count(s):
        """499 를 글자로 세든 UTF-16 으로 세든(그림 글자는 둘) 우리 글이다. 앞만 비슷한 딴 글은 아니다."""
        for t in ("😀" + "가" * 600, "📌 가나" * 130, "😀" * 20 + "가" * 470, "😀" * 300):
            u = t.encode("utf-16-le")[:998].decode("utf-16-le", "ignore")
            s.assertTrue(M.shown_as(u + "…", t), t[:3])
            if len(t) > 500:
                s.assertTrue(M.shown_as(t[:499] + "…", t), t[:3])
            s.assertFalse(M.shown_as(u[:-9] + "…", t), t[:3])
        whole = "😀" * 20 + "가" * 470 + "…"
        s.assertTrue(M.shown_as(whole, whole))
        s.assertFalse(M.shown_as("가" * 485 + "…", "가" * 499 + "나" * 50))

    def test_rows_below_that_always_stay(s):
        """맨 아래에 옛 실패 줄이 여럿 있으면 새 글은 그 위로 든다."""
        bad_ = E("AXRow", [E("AXCell", [E("AXStaticText", value="업로드 실패")])])
        w = Win(old=("가", "나"))
        w.tb.a["rows"] += [bad_] * 9
        w.after = lambda: w.tb.a["rows"].insert(2, w.tb.a["rows"].pop())
        w.text("하나")

    def test_draft_untouched(s):
        w = Win()
        w.inp.a["value"] = "쓰시던 글"
        with s.assertRaisesRegex(M.Stop, "draft_present"):
            w.text("하나")
        s.assertEqual((w.inp.a["value"], w.log), ("쓰시던 글", []))

    def test_same_draft_by_person_untouched(s):
        """사람이 마침 같은 글을 쓰고 있었으면 비우지 않는다."""
        w = Win()
        w.inp.a["value"] = "하나"
        with s.assertRaises(M.Stop):
            w.text("하나")
        s.assertEqual((w.inp.a["value"], w.log), ("하나", []))

    def test_input_unreadable_stops(s):
        w = Win()
        w.rc = -25204
        with s.assertRaisesRegex(M.Stop, "input_unreadable"):
            w.text("하나")
        s.assertEqual(w.log, [])

    def test_stopped_before_press_clears_only_ours(s):
        for what, left in (("front", ""), ("typed", "하나ㅋ"), ("second", "")):
            w = Win()

            def on(v, what=what, w=w):
                if v and what == "front":
                    w.front = True
                if v and what == "typed":
                    w.inp.a["value"] = "하나ㅋ"
                if v and what == "second":
                    w.wins.append(E("AXWindow", title="가짜방"))
            w.on_set = on
            with s.assertRaises(M.Stop):
                w.text("하나")
            s.assertEqual((w.inp.a["value"], w.log), (left, []), what)

    def test_front_or_locked_before_press(s):
        for k in ("front", "locked"):
            w = Win()
            setattr(w, k, True)
            with s.assertRaises(M.Stop):
                w.text("하나")
            s.assertEqual((w.inp.a["value"], w.log), ("", []))

    def test_error_after_press_is_not_unsent(s):
        w = Win()
        w.shows = False

        def broken():
            w.rc = -25204
        w.after = broken
        with s.assertRaises(M.Unknown):
            w.text("하나")
        s.assertTrue(M.PRESSED["yes"])

    def test_press_dead_is_unknown_and_kept(s):
        """눌렀는데 아무 일도 없음 = 모름. 입력칸의 글은 지우지 않는다(늦게 나가는 중일 수 있음)."""
        w = Win()
        w.works = False
        with s.assertRaises(M.Unknown):
            w.text("하나")
        s.assertEqual(w.inp.a["value"], "하나")

    def test_no_send_button(s):
        w = Win()
        w.win.kids = [k for k in w.win.kids if k.a.get("title") != "전송"]
        with s.assertRaisesRegex(M.Stop, "layout_changed"):
            w.text("하나")
        s.assertEqual(w.inp.a["value"], "")


def row_of(name, size="", **k):
    return E("AXRow", [E("AXCell", [E("AXTextField", value=name, **k), E("AXStaticText", value=size)])])


class Panel(Win):
    """「열기」 시트가 뜨는 카톡. 사이드바 → 위치 메뉴 → 홈 → 이번 폴더 → 파일 → 열기 → 1개 전송."""
    def __init__(w, side=("다운로드", "문서", "데스크탑"), **k):
        super().__init__()
        w.home, w.at, w.x = os.path.basename(M.HOME), "최근 항목", None
        w.size, w.twin, w.menu_has_home, w.sheet_size, w.sheet_name, w.menus = "3바이트", False, True, "3바이트", None, 0
        w.bar = E("AXOutline", desc="사이드바")
        w.bar.a["rows"] = [E("AXRow", [E("AXStaticText", value=n)], set=lambda n=n: w.move(n)) for n in side]
        w.pop = E("AXPopUpButton", id="where popup", value=lambda _: w.at, press=w.menu)
        w.list = E("AXOutline", id="ListView", rows=lambda _: w.files(), sel=lambda _: w.chosen)
        w.panel = E("AXSheet", [w.pop, E("AXGroup", [w.bar, w.list]), E("AXButton", id="OKButton", press=w.opened), E("AXButton", title="취소", press=w.shut)], id="open-panel")
        w.attach.a["press"] = lambda: w.win.kids.append(w.panel)
        w.chosen = []

    def move(w, n):
        w.at = n

    def menu(w):
        w.menus += 1
        names = ["문서"] + ([w.home] if w.menu_has_home else []) + ["Macintosh HD"]
        m = E("AXMenu", AXCancel=lambda: w.pop.kids.clear())
        m.kids = [E("AXMenuItem", title=n, press=lambda n=n: (w.pop.kids.clear(), w.move(n))) for n in names]
        w.pop.kids.append(m)

    def files(w):
        b = os.path.basename(w.x.copy["dir"])
        if w.at == w.home:
            return [row_of("딴 폴더"), row_of(b, AXOpen=lambda: w.move(b))]
        if w.at == b:
            r = row_of(w.x.name, w.size)
            r.a["set"] = lambda: w.chosen.append(r)
            return [r] + ([row_of(w.x.name)] if w.twin else [])
        return [row_of(w.x.name)]      # 다른 폴더에 이름이 같은 딴 파일

    def shut(w):
        w.win.kids = [k for k in w.win.kids if k.role != "AXSheet"]

    def opened(w):
        w.shut()
        w.win.kids.append(E("AXSheet", [E("AXStaticText", value=w.sheet_name or w.x.name), E("AXStaticText", value=w.sheet_size),
                                        E("AXButton", title="1개 전송", press=w.sent), E("AXButton", title="취소", press=w.shut)], id="confirm"))

    def sent(w):
        w.shut()
        return -25200

    def file(w, name="가.pdf"):
        d = tempfile.mkdtemp()
        with open(d + "/" + name, "w") as f:
            f.write("abc")
        w.x = item("file", d + "/" + name)
        try:
            with patched(dict(tree(w), HOME=d)):
                w.home = os.path.basename(d)
                w.x.copy = M.stage(w.x)
                try:
                    M.send_file(M.Room(w, w.name), w.x)
                finally:
                    w.cleaned = M.unstage(w.x.copy)
        finally:
            shutil.rmtree(d)


class Sheet(unittest.TestCase):
    def stop(s, w, why, err=None):
        with s.assertRaisesRegex(err or M.Stop, why):
            w.file()
        s.assertNotIn("1개 전송", w.log)
        s.assertEqual([k for k in w.win.kids if k.role == "AXSheet"], [], "띄운 시트를 안 닫음")
        s.assertIsNone(w.x.at)

    def test_picks_and_presses_once(s):
        w = Panel()
        w.file()
        s.assertEqual(w.log.count("1개 전송"), 1)
        s.assertIsNotNone(w.x.at)
        s.assertTrue(w.cleaned)
        s.assertEqual(w.menus, 1)

    def test_any_standard_row_or_none(s):
        for side in (("문서",), ("데스크탑",), ()):
            w = Panel(side)
            w.file()
            s.assertEqual(w.log.count("1개 전송"), 1, side)

    def test_already_home_needs_no_menu(s):
        w = Panel()
        w.attach.a["press"] = lambda: (w.move(w.home), w.win.kids.append(w.panel))
        w.file()
        s.assertEqual(w.menus, 0)

    def test_home_twice_in_menu(s):
        w = Panel()
        real = w.menu
        w.pop.a["press"] = lambda: (real(), w.pop.kids[0].kids.append(E("AXMenuItem", title=w.home)))
        w.file()
        s.assertEqual(w.log.count("1개 전송"), 1)

    def test_no_home_in_menu(s):
        w = Panel()
        w.menu_has_home = False
        s.stop(w, "layout_changed home")
        s.assertEqual(w.pop.kids, [], "메뉴를 띄운 채 둠")

    def test_typing_keeps_menu_away(s):
        w = Panel()
        w.idle = .1
        s.stop(w, "person_typing", M.Busy)
        s.assertEqual((w.menus, w.log), (0, []), "쓰시는 중에 시트를 띄움")

    def test_typing_starts_after_sheet(s):
        w = Panel()
        w.attach.a["press"] = lambda: (setattr(w, "idle", .1), w.win.kids.append(w.panel))
        s.stop(w, "person_typing", M.Busy)
        s.assertEqual(w.menus, 0)

    def test_sheet_drawn_late(s):
        """시트가 뜬 뒤 위치 단추와 목록이 몇 초 늦게 그려짐(2027-01-02 250MB 뒤의 그림에서 실측) → 기다렸다 고른다."""
        w = Panel()
        full = list(w.panel.kids)

        def show():
            t0 = w.now
            w.panel.kids = full[2:]
            w.win.kids.append(w.panel)
            w.tick = lambda: w.now > t0 + 5 and setattr(w.panel, "kids", full)
        w.attach.a["press"] = show
        w.file()
        s.assertEqual(w.log.count("1개 전송"), 1)
        w = Panel()
        w.panel.kids = w.panel.kids[2:]
        s.stop(w, "layout_changed open_panel")

    def test_twin_or_wrong_size(s):
        w = Panel()
        w.twin = True
        s.stop(w, "file_row=2")
        w = Panel()
        w.size = "9MB"
        s.stop(w, "content_changed")
        w = Panel()
        w.sheet_size = "9MB"
        s.stop(w, "content_changed")
        w = Panel()
        w.sheet_name = "딴.pdf"
        s.stop(w, "layout_changed")

    def test_draft_while_picking(s):
        w = Panel()
        w.panel.kids[1].kids[1].a["sel"] = lambda _: (w.inp.a.update(value="쓰기 시작"), w.chosen)[1]
        s.stop(w, "draft_present")
        s.assertEqual(w.inp.a["value"], "쓰기 시작")

    def test_copy_changed_before_press(s):
        w = Panel()
        real = w.opened

        def opened():
            with open(M.copy_path(w.x.copy), "a") as f:
                f.write("d")
            real()
        w.panel.kids[2].a["press"] = opened
        s.stop(w, "content_changed")

    def test_no_confirm_sheet_after_open_is_unknown(s):
        """「열기」 를 누른 뒤 시트가 그대로 → 늦게 먹을 수 있으므로 모름."""
        w = Panel()
        w.panel.kids[2].a["press"] = lambda: None
        with s.assertRaises(M.Unknown):
            w.file()


    def test_stop_asked_at_any_step(s):
        """그만두라는 말이 몇째 물음에 오든: 안 눌렀으면 멈춤(시트를 닫음) · 「열기」 나 「전송」 을 눌렀으면 안 나감이라 하지 않음."""
        kinds = set()
        for direct in (False, True):      # True = 확인 시트 없이 「열기」 에서 바로 올라가는 꼴
            for at in range(1, 12):
                w, c = Panel(), [0]
                if direct:
                    w.panel.kids[2].a["press"] = lambda w=w: w.shut()

                def ask(c=c, at=at):
                    c[0] += 1
                    return c[0] >= at
                with patched({"CUT": {"cut": False, "ask": ask}}):
                    try:
                        w.file()
                        got = "눌림"
                    except M.Cut:
                        got = "멈춤"
                    except M.Unknown:
                        got = "모름"
                pressed = "1개 전송" in w.log or (direct and "OKButton" in w.log)
                s.assertEqual(got == "멈춤", not pressed, (direct, at, w.log))
                s.assertEqual([k for k in w.win.kids if k.role == "AXSheet"], [], (direct, at))
                kinds.add((direct, got))
        s.assertEqual(kinds, {(False, "멈춤"), (False, "눌림"), (True, "멈춤"), (True, "모름"), (True, "눌림")})


class Copies(unittest.TestCase):
    def setUp(s):
        s.d = tempfile.mkdtemp()
        s.addCleanup(shutil.rmtree, s.d)
        for n in ("copies.json",):
            if os.path.exists(STATE + "/" + n):
                os.unlink(STATE + "/" + n)
        with open(s.d + "/가.txt", "w") as f:
            f.write("abc")
        p = patched({"HOME": s.d})
        p.__enter__()
        s.addCleanup(p.__exit__, None, None, None)
        s.x = item("file", s.d + "/가.txt")

    def dirs(s):
        return [n for n in os.listdir(s.d) if n.startswith("cysr-kakao-")]

    def test_made_private_and_removed(s):
        c = M.stage(s.x)
        s.assertEqual(os.stat(c["dir"]).st_mode & 0o777, 0o700)
        s.assertTrue(M.unstage(c))
        s.assertEqual((s.dirs(), os.path.exists(s.x.path)), ([], True))

    def test_changed_since_approval(s):
        with open(s.x.path, "a") as f:
            f.write("d")
        with s.assertRaisesRegex(M.Stop, "content_changed"):
            M.stage(s.x)
        s.assertEqual(s.dirs(), [])

    def test_source_gone(s):
        os.unlink(s.x.path)
        with s.assertRaisesRegex(M.Stop, "copy_failed"):
            M.stage(s.x)
        s.assertEqual(s.dirs(), [])

    def test_not_ours_is_left(s):
        c = M.stage(s.x)
        with open(c["dir"] + "/사람 것.txt", "w") as f:
            f.write("x")
        real = os.listdir
        with unittest.mock.patch("os.listdir", lambda p: sorted(real(p), key=lambda n: "사람" in M.nfc(n))):      # 우리 파일이 먼저 보여도
            s.assertFalse(M.unstage(c))
        s.assertEqual(sorted(M.nfc(n) for n in os.listdir(c["dir"])), ["가.txt", "사람 것.txt"], "하나라도 지움")
        os.unlink(c["dir"] + "/사람 것.txt")
        os.rename(c["dir"], c["dir"] + "-old")
        os.mkdir(c["dir"])
        s.assertFalse(M.unstage(c), "이름만 같은 딴 폴더를 지움")
        for bad_ in (s.d, s.d + "/문서", "/"):
            s.assertFalse(M.unstage(dict(c, dir=bad_)))

    def test_finder_leftover_removed(s):
        c = M.stage(s.x)
        with open(c["dir"] + "/.DS_Store", "w") as f:
            f.write("x")
        s.assertTrue(M.unstage(c))
        s.assertEqual(s.dirs(), [])

    def test_old_copies_swept_after_a_day(s):
        c = M.stage(s.x)
        M.sweep_copies()
        s.assertEqual(len(s.dirs()), 1)
        with patched({"wall": lambda: time.time() + 90000}):
            M.sweep_copies()
        s.assertEqual((s.dirs(), M.read_json(STATE + "/copies.json")), ([], []))


class Fake:
    """plan 과 _work 가 보는 가짜 카톡(목록만)."""
    names, mine, pid = ["가짜방", "쌍둥이", "쌍둥이", ME], ME, 7

    def __init__(s):
        s.me = [ME]

    def my_name(s):
        return ME

    def count(s, n):
        return s.names.count(n)


class Verbs(unittest.TestCase):
    def setUp(s):
        s.d, s.late, s.version = tempfile.mkdtemp(), False, "26(1)"
        s.addCleanup(shutil.rmtree, s.d)
        for n in os.listdir(STATE):
            p = os.path.join(STATE, n)
            shutil.rmtree(p) if os.path.isdir(p) else os.unlink(p)
        s.ran, s.end, s.during = [], {}, None

        def run(rooms, tell=lambda: None, wait_min=0, app=None):
            if s.during:
                s.during(rooms)
            for name, its in rooms:
                for x in its:
                    s.ran.append((name, x.kind))
                    x.touched = True
                    x.state, x.why = s.end.get((name, x.kind), ("OK", ""))
            tell()

        class Popen:
            def __init__(p, a, **k):
                s.spawn = (a, k)
                s.late or M.main(a[4:])
        for k, v in dict(gate=lambda: None, look=Fake, Kakao=Fake, run=run, kakao_version=lambda pid: s.version, sleep=lambda x: None, _signals=lambda: [], CUT={"cut": False, "ask": lambda: False}).items():
            p = patched({k: v})
            p.__enter__()
            s.addCleanup(p.__exit__, None, None, None)
        p = patched({"subprocess": types.SimpleNamespace(Popen=Popen, run=subprocess.run, DEVNULL=subprocess.DEVNULL, SubprocessError=subprocess.SubprocessError)})
        p.__enter__()
        s.addCleanup(p.__exit__, None, None, None)

    def file(s, name, text="글글"):
        with open(os.path.join(s.d, name), "w", encoding="utf-8") as f:
            f.write(text)
        return os.path.join(s.d, name)

    def call(s, *a):
        o = io.StringIO()
        with contextlib.redirect_stdout(o):
            rc = M.main(list(a))
        s.assertEqual(o.getvalue().count("\n"), 1, o.getvalue())
        return rc, json.loads(o.getvalue())

    def plan(s, *a):
        rc, d = s.call("plan", *(a or ("--room", "가짜방", "--text-file", s.file("t.txt"))))
        s.assertEqual(rc, 0, d)
        return d

    def send(s, d, ans="네", meaning="yes", *more):
        return s.call("send", "--plan", d["plan"], "--answer-file", s.file("ans.txt", ans), "--meaning", meaning, *more)

    def test_plan_says_what_and_sends_nothing(s):
        d = s.plan("--room", "가짜방", "--text-file", s.file("t.txt", "안녕하세요\n둘째 줄"), "--file", s.file("가.pdf"), "--me", "--file", s.file("나.png"))
        for w in ("「가짜방」 방", "안녕하세요\n둘째 줄", "가.pdf", "「나와의 채팅」", "나.png", "보낼까요?"):
            s.assertIn(w, d["say"])
        s.assertEqual(s.ran, [])

    def test_first_time_tries_own_room_first(s):
        d = s.plan("--room", "가짜방", "--text-file", s.file("t.txt"), "--file", s.file("가.mp4"))
        s.assertIn("「나와의 채팅」 에 시험으로 글, 작은 그림", d["say"])
        rc, o = s.send(d)
        s.assertEqual(rc, 0, o)
        s.assertEqual(s.ran, [(ME, "text"), (ME, "image"), ("가짜방", "text"), ("가짜방", "video")])
        s.ran.clear()
        d = s.plan("--room", "가짜방", "--file", s.file("나.png"))
        s.assertNotIn("시험", d["say"])
        s.send(d)
        s.assertEqual(s.ran, [("가짜방", "image")])

    def test_trial_failed_sends_nothing_to_people(s):
        for st, why in (("UNKNOWN", ""), ("FAILED", ""), ("NOT_SENT", "layout_changed x")):
            s.ran.clear()
            s.end = {(ME, "text"): (st, why)}
            rc, o = s.send(s.plan())
            s.assertEqual((rc, s.ran), (5, [(ME, "text")]), o)
            s.assertIn("안 나갔습니다", o["say"])
            s.assertEqual(M.proven("26(1)"), set())

    def test_proof_dies_with_kakao_or_tool(s):
        M.prove("26(1)", ["text"])
        s.assertEqual(M.proven("26(1)"), {"text"})
        s.assertEqual((M.proven("27(1)"), M.proven("")), (set(), set()))
        with patched({"tool_sha": lambda: "0"}):
            s.assertEqual(M.proven("26(1)"), set())

    def test_twin_and_missing_rooms(s):
        for n, w in (("쌍둥이", "둘 넘게"), ("없는방", "찾지 못했습니다"), ("가짜방 ", "찾지 못했습니다")):
            rc, o = s.call("plan", "--room", n, "--text-file", s.file("t.txt"))
            s.assertEqual(rc, 5)
            s.assertIn(w, o["say"])
            s.assertNotIn("plan", o)

    def test_limits(s):
        t = s.file("t.txt")
        many = [x for i in range(11) for x in ("--file", s.file("%d.pdf" % i))]
        for a in (["--room", "가", "--text-file", t, "--room", "나", "--text-file", t, "--room", "다", "--text-file", t], ["--room", "가짜방"] + many):
            rc, o = s.call("plan", *a)
            s.assertEqual((rc, o["reason"]), (5, "too_many"))
        s.plan("--room", "가짜방", *many[:20])

    def test_bad_items(s):
        t = s.file("t.txt")
        os.mkdir(s.d + "/b")
        with open(s.d + "/b/t.txt", "w") as f:
            f.write("x")
        with open(s.d + "/cp949.txt", "wb") as f:
            f.write(b"\xb0\xa1")
        for a in (["--room", "가짜방"], ["--room", "가짜방", "--file", s.d + "/없음"], ["--room", "가짜방", "--file", s.file("빈.pdf", "")], ["--room", "가짜방", "--file", s.d],
                  ["--room", "가짜방", "--text-file", s.file("빈.txt", " \n")], ["--room", "가짜방", "--text-file", s.d + "/cp949.txt"],
                  ["--room", "가짜방", "--file", t, "--file", s.d + "/b/t.txt"], ["--room", "가짜방", "--text-file", t, "--room", "가짜방", "--text-file", t], []):
            rc, o = s.call("plan", *a)
            s.assertEqual((rc, o["ok"]), (2, False), (a, o))

    def test_only_yes_sends(s):
        for m in ("no", "unclear"):
            s.assertEqual(s.send(s.plan(), "글쎄", m)[0], 5)
        s.assertEqual(s.send(s.plan(), " ")[0], 2)
        s.assertEqual(s.ran, [])

    def test_once_only_and_ten_minutes(s):
        d = s.plan()
        s.assertEqual(s.send(d)[0], 0)
        n = len(s.ran)
        rc, o = s.send(d)
        s.assertEqual((rc, o["reason"], len(s.ran)), (5, "already_used", n))
        d = s.plan()
        for off in (601, -5):
            with patched({"wall": lambda off=off: time.time() + off}):
                s.assertEqual(s.send(d)[1]["reason"], "plan_expired")
        s.assertEqual(len(s.ran), n)

    def test_changed_after_asking(s):
        for k in ("--text-file", "--file"):
            d = s.plan("--me", k, s.file("가.txt"))
            s.file("가.txt", "바뀐 글")
            rc, o = s.send(d)
            s.assertEqual((rc, o["reason"], s.ran), (5, "content_changed", []))

    def test_result_never_mixes(s):
        M.prove("26(1)", ["text", "file", "image"])
        a = ("--room", "가짜방", "--text-file", s.file("t.txt"), "--file", s.file("가.pdf"), "--file", s.file("나.png"), "--file", s.file("다.mp4"))
        s.end = {("가짜방", "file"): ("FAILED", ""), ("가짜방", "image"): ("UNKNOWN", ""), ("가짜방", "video"): ("NOT_SENT", "kakao_in_front")}
        rc, o = s.send(s.plan(*a))
        s.assertEqual((rc, o["ok"]), (4, False))
        for w in ("보냈습니다(방에서 확인) — 글.", "실패했습니다 — 파일 「가.pdf」", "모르겠습니다 — 그림 「나.png」", "다시 보내지 말고", "안 나갔습니다 — 동영상 「다.mp4」"):
            s.assertIn(w, o["say"])
        s.end = {("가짜방", "text"): ("NOT_SENT", "person_typing")}
        s.assertEqual(s.send(s.plan())[0], 3)

    def test_worker_dies(s):
        """보내던 프로세스가 말없이 죽음 → 손댄 것은 모름 · 안 댄 것은 안 나감."""
        d = s.plan("--me", "--text-file", s.file("t.txt"), "--file", s.file("가.pdf"))
        p = M.job_path(d["plan"])
        j = M.read_json(p)
        j.update(state="sending", owner=999999, sent_at=time.time())
        j["rooms"][0]["items"][0].update(state="WAIT", touched=True, why="")
        M.write_json(p, j)
        rc, o = s.call("result", "--plan", d["plan"], "--wait", "0")
        s.assertEqual((rc, [x["state"] for x in o["items"]]), (4, ["UNKNOWN", "NOT_SENT"]))
        s.assertNotIn("「취소」", o["say"])
        d = s.plan()
        j = M.Job(d["plan"])
        j.move(lambda x: True, lambda x: x.update(state="sending", owner=999999, sent_at=1, tried=[{"kind": "file", "state": "WAIT", "why": "", "touched": True}]))
        o = s.call("result", "--plan", d["plan"], "--wait", "0")[1]
        s.assertIn("작은 파일 나갔는지 모름", o["say"])
        s.assertIn("「취소」 를 눌러 주세요", o["say"])

    def test_still_sending(s):
        d = s.plan()
        p = M.job_path(d["plan"])
        j = M.read_json(p)
        j.update(state="sending", sent_at=time.time())
        M.write_json(p, j)
        rc, o = s.call("result", "--plan", d["plan"], "--wait", "0")
        s.assertEqual((rc, o["state"]), (3, "sending"))

    def test_error_inside_is_not_called_unsent(s):
        def boom(rooms, tell=None, wait_min=0, app=None):
            rooms[0][1][0].touched = True
            raise ValueError("x")
        with patched({"run": boom}):
            rc, o = s.send(s.plan("--me", "--text-file", s.file("t.txt"), "--file", s.file("가.pdf")))
        s.assertEqual((rc, [x["state"] for x in o["items"]]), (4, ["UNKNOWN", "NOT_SENT"]))

    def test_cancel_before_send(s):
        d = s.plan()
        s.assertEqual(s.call("cancel", "--plan", d["plan"])[0], 0)
        s.assertEqual((s.send(d)[1]["reason"], s.ran), ("cancelled", []))

    def work(s, d):
        return M.main(["_work", "--plan", d["plan"]])

    def test_second_worker_does_nothing(s):
        """같은 일감에 보내는 프로세스가 둘 → 하나만 보낸다(겹쳐 떠도 · 앞의 것이 끝난 뒤라도)."""
        d = s.plan("--me", "--text-file", s.file("t.txt"))
        again = []
        s.during = lambda rooms: again.append(s.work(d))
        with unittest.mock.patch.object(M.Job, "hold", lambda j, ext, secs, real=M.Job.hold: real(j, ext, 0 if ext == ".alive" else secs)):
            s.assertEqual(s.send(d)[0], 0)
        s.during = None
        again.append(s.work(d))
        s.assertEqual((again, s.ran), ([2, 2], [(ME, "text")]))

    def test_worker_late_after_closed(s):
        """끝내 안 뜬 것으로 닫고 「안 나감」 이라 말한 뒤에 늦게 뜸 → 보내지 않는다."""
        d = s.plan()
        s.late = True
        s.assertEqual(s.send(d, "네", "yes", "--wait", "0")[1]["state"], "sending")
        with patched({"wall": lambda: time.time() + M.START_WAIT + 1}):
            rc, o = s.call("result", "--plan", d["plan"], "--wait", "0")
        s.assertEqual((rc, o["items"][0]["state"]), (5, "NOT_SENT"))
        s.assertEqual((s.work(d), s.ran), (2, []))

    def test_cancel_while_starting(s):
        """「네」 뒤 프로세스가 아직 안 떴을 때 그만두라 하심 → 뜬 뒤에도 안 보낸다."""
        d = s.plan()
        s.late = True
        s.send(d, "네", "yes", "--wait", "0")
        M.Job(d["plan"]).ask_stop()
        s.work(d)
        rc, o = s.call("result", "--plan", d["plan"], "--wait", "0")
        s.assertEqual((rc, [r for r in s.ran if r[0] != ME]), (5, []), o)

    def test_cancel_during_trial(s):
        """시험을 보내는 사이 그만두라 하심(신호가 안 먹는 때) → 사람 방에는 안 간다."""
        d = s.plan()
        s.during = lambda rooms: M.Job(d["plan"]).ask_stop()
        rc, o = s.send(d)
        s.assertEqual((rc, s.ran, o["items"][0]["why"]), (5, [(ME, "text")], "cut"))

    def test_kakao_updated_after_asking(s):
        M.prove("26(1)", ["text"])
        for change in ("version", "proof"):
            d = s.plan()
            s.assertNotIn("시험", d["say"])
            if change == "version":
                s.version = "27(1)"
            else:
                s.version = "26(1)"
                os.unlink(STATE + "/verified.json")
            rc, o = s.send(d)
            s.assertEqual((rc, s.ran, o["items"][0]["why"]), (5, [], "kakao_changed"))
            s.version = "26(1)"

    def test_all_words_shown_before_asking(s):
        long_ = "가" * 1200
        s.assertIn("모두 1200자 가운데 앞 1000자", s.plan("--me", "--text-file", s.file("t.txt", long_))["say"])
        s.assertIn("끝말", s.plan("--me", "--text-file", s.file("t.txt", "첫 줄\n" * 50 + "끝말"))["say"])

    def test_done_job_keeps_no_paths(s):
        d = s.plan("--me", "--text-file", s.file("t.txt", "비밀 글"), "--file", s.file("가.pdf"))
        with open(M.job_path(d["plan"]), encoding="utf-8") as f:
            s.assertNotIn("비밀 글", f.read())
        s.send(d)
        with open(M.job_path(d["plan"]), encoding="utf-8") as f:
            s.assertNotIn(s.d, f.read())

    def test_bad_plan_ids(s):
        for i in ("../../x", "", "zz", "0" * 12):
            for rc, o in (s.call("result", "--plan", i), s.call("cancel", "--plan", i), s.send({"plan": i})):
                s.assertEqual((rc, o["reason"]), (4, "no_record"))
                s.assertIn("다시 보내지 말고", o["say"])

    def test_signal_during_trial(s):
        """시험이 잘 된 바로 뒤에 신호로 끊김 → 사람 방에는 안 간다."""
        d = s.plan()
        s.during = lambda rooms: M.CUT.update(cut=True)
        rc, o = s.send(d)
        s.assertEqual((rc, s.ran), (5, [(ME, "text")]), o)

    def test_cancel_tells_the_living_worker(s):
        """살아 있는 프로세스를 죽었다고 보지 않고, 그만두라면 표지를 남긴다(번호로 신호를 보내지 않음)."""
        d = s.plan()
        j = M.Job(d["plan"])
        j.move(lambda x: True, lambda x: x.update(state="sending", sent_at=1, owner=4242))
        hit = []
        with j.hold(".alive", 0), unittest.mock.patch("os.kill", lambda *a: hit.append(a)):
            s.assertEqual(s.call("result", "--plan", d["plan"], "--wait", "0")[1]["state"], "sending")
            with patched({"clock": iter(range(0, 10 ** 6, 50)).__next__}):
                s.assertEqual(s.call("cancel", "--plan", d["plan"])[1]["state"], "sending")
        s.assertEqual(hit, [])
        s.assertTrue(j.stop_asked())

    def test_ledger_has_no_names(s):
        s.send(s.plan("--room", "가짜방", "--text-file", s.file("t.txt", "비밀 글"), "--file", s.file("비밀.pdf")))
        with open(STATE + "/ledger.jsonl", encoding="utf-8") as f:
            t = f.read()
        s.assertIn('"event": "done"', t)
        for w in ("가짜방", "비밀", ME, s.d):
            s.assertNotIn(w, t)
        for n in os.listdir(STATE):
            if n.endswith((".json", ".jsonl")):
                s.assertEqual(os.stat(STATE + "/" + n).st_mode & 0o077, 0, n)

    def test_trial_outcome_is_told(s):
        for st, word in (("UNKNOWN", "글 나갔는지 모름"), ("FAILED", "글 실패")):
            s.end = {(ME, "text"): (st, "x sheet_left")}
            rc, o = s.send(s.plan())
            s.assertIn("「나와의 채팅」 시험: " + word, o["say"])
            s.assertIn("「취소」 를 눌러 주세요", o["say"])
        s.end = {}
        s.assertNotIn("시험:", s.send(s.plan())[1]["say"])

    def test_same_words_shown_and_sent(s):
        raw = "\ufeff\r\n  들여 쓴 첫 줄\r\n둘째 줄  \r\n\r\n".encode("utf-8")
        s.assertEqual(M.clean(raw), "들여 쓴 첫 줄\n둘째 줄")
        with open(s.d + "/w.txt", "wb") as f:
            f.write(raw)
        s.assertIn("글 「들여 쓴 첫 줄\n둘째 줄」", s.plan("--me", "--text-file", s.d + "/w.txt")["say"])

    def test_cancelled_job_keeps_no_paths(s):
        d = s.plan()
        s.call("cancel", "--plan", d["plan"])
        with open(M.job_path(d["plan"]), encoding="utf-8") as f:
            s.assertNotIn(s.d, f.read())

    def test_living_or_half_old_job_not_swept(s):
        """표지와 잠금만 오래되고 일감은 방금 바뀐 것 · 오래됐어도 프로세스가 산 것은 하나도 안 지운다."""
        d = s.plan()
        j = M.Job(d["plan"])
        j.ask_stop()
        os.utime(j.side(".stop"), (1, 1))
        M.sweep_jobs()
        s.assertTrue(j.stop_asked())
        with j.hold(".alive", 0):
            for e in (".json", ".alive", ".stop"):
                os.utime(j.side(e), (1, 1))
            M.sweep_jobs()
            s.assertTrue(j.stop_asked() and os.path.exists(j.path))
        M.sweep_jobs()
        s.assertEqual([n for n in os.listdir(STATE) if d["plan"] in n], [])

    def test_worker_starting_while_swept(s):
        """오래된 일감을 치우는 바로 그사이에 프로세스가 뜸 → 보내지 않는다."""
        d = s.plan("--me", "--text-file", s.file("t.txt"))
        j = M.Job(d["plan"])
        j.move(lambda x: True, lambda x: x.update(state="sending", sent_at=1))
        j.ask_stop()
        for e in (".json", ".stop"):
            os.utime(j.side(e), (1, 1))
        got, real = [], os.unlink

        def unlink(f, **k):
            if not got and d["plan"] in str(f):
                got.append(None)
                with unittest.mock.patch.object(M.Job, "hold", lambda q, e, secs, h=M.Job.hold: h(q, e, 0)):
                    got.append(s.work(d))
            return real(f, **k)
        with unittest.mock.patch("os.unlink", unlink):
            M.sweep_jobs()
        s.assertEqual((got, s.ran, s.work(d)), ([None, 2], [], 2))

    def test_stop_while_waiting_for_other_work(s):
        d = s.plan()
        s.late = True
        s.send(d, "네", "yes", "--wait", "0")
        M.Job(d["plan"]).ask_stop()
        with M.grab_lock(0):
            s.work(d)
        s.assertEqual(s.call("result", "--plan", d["plan"])[1]["items"][0]["why"], "cut")

    def test_jobs_swept(s):
        d = s.plan()
        for n in os.listdir(STATE):
            if d["plan"] in n:
                os.utime(os.path.join(STATE, n), (1, 1))
        s.plan()
        s.assertFalse(os.path.exists(M.job_path(d["plan"])))

    def test_lock_held_by_other_work(s):
        if os.name == "nt":
            s.skipTest("맥 전용")
        with M.grab_lock(0), patched({"clock": iter(range(0, 10 ** 6, 50)).__next__}):
            s.assertEqual(s.call("plan", "--room", "가짜방", "--text-file", s.file("t.txt"))[1]["reason"], "other_work")

    def test_spawn_is_detached(s):
        s.send(s.plan())
        s.assertTrue(s.spawn[1]["start_new_session"])
        s.assertEqual(s.spawn[0][1:3], ["-I", "-B"])

    def test_every_reason_has_words(s):
        """도구가 내는 까닭마다 사용자에게 할 말이 있다."""
        import re
        with open(T, encoding="utf-8") as f:
            src = f.read()
        known = [k for k, _ in M.WHY]
        for c in set(re.findall(r'(?:Stop|Busy)\("([a-z_]+)', src)) - {"bad_name", "not_opened", "input_unreadable", "panel_still_open", "error"}:
            s.assertTrue(any(c.startswith(k) or k.startswith(c) for k in known), c)


class Look(unittest.TestCase):
    """보낼 수 없는 맥에서의 말 — 누르는 것 0."""
    def check(s, **k):
        bar = E("bar", [E("AXMenuBarItem", title=t) for t in k.pop("bar", ("카카오톡", "파일", "창"))])
        app = E("app", front=k.pop("front", False), windows=[E("AXWindow", title=t) for t in k.pop("wins", ("카카오톡",))])
        app.a["bar"] = bar
        w = Win()
        hand = dict(tree(w), trusted=lambda: True, locked=lambda: False, kakao_pids=lambda: [7], app_for=lambda p: app, kakao_version=lambda p: "1(1)", gate=lambda: None)
        real = hand["get"]
        hand["get"] = lambda e, a: bar if a == "AXMenuBar" else real(e, a)
        hand.update(k)
        o = io.StringIO()
        with patched(hand), contextlib.redirect_stdout(o):
            rc = M.main(["check"])
        s.assertEqual(w.log, [])
        return rc, json.loads(o.getvalue())

    def test_words(s):
        s.assertEqual(s.check()[0], 0)
        for k, reason, word in ((dict(trusted=lambda: False), "no_accessibility", "손쉬운 사용에서 cysr 을 켜"), (dict(locked=lambda: True), "screen_locked", "잠겨"),
                                (dict(kakao_pids=lambda: []), "kakao_not_running", "꺼져 있습니다"), (dict(kakao_pids=lambda: [7, 8]), "kakao_multiple", "하나만"),
                                (dict(wins=("로그인",)), "logged_out", "로그인해"), (dict(bar=("KakaoTalk", "File", "Window")), "not_korean", "한국어가 아니어서"),
                                (dict(front=None, read=lambda e, a: (-25211, None)), "no_answer", "껐다 켜"),
                                (dict(front=None, read=lambda e, a: (-25204, None)), "front_unknown", "조금 뒤에")):
            rc, o = s.check(**k)
            s.assertEqual((rc, o["ok"], o["reason"]), (3 if reason == "front_unknown" else 5, False, reason))
            s.assertIn(word, o["say"])
            s.assertEqual(o.get("next_action"), "open-settings accessibility" if reason.startswith("no_a") else None)


class Gate(unittest.TestCase):
    def test_who_and_where(s):
        old = os.environ.get("CYS_ROLE")
        s.addCleanup(lambda: os.environ.__setitem__("CYS_ROLE", old) if old is not None else os.environ.pop("CYS_ROLE", None))
        os.environ["CYS_ROLE"] = "worker-2"
        s.assertEqual(M.gate(), "not_master")
        os.environ["CYS_ROLE"] = "master"
        with patched({"DARWIN": False}):
            s.assertEqual(M.gate(), "windows" if os.name == "nt" else "not_mac")
        for g, w in (("windows", "윈도우에서는 아직 뒤에서 보내지 못합니다"), ("not_master", "본부 마스터만")):
            o = io.StringIO()
            with patched({"gate": lambda g=g: g}), contextlib.redirect_stdout(o):
                for a in (["check"], ["plan", "--room", "가", "--text-file", "x"], ["send", "--plan", "0" * 12, "--answer-file", "x", "--meaning", "yes"]):
                    s.assertEqual(M.main(a), 5)
            s.assertEqual(o.getvalue().count(w), 3)

    def test_signal_only_raises_a_flag(s):
        if os.name == "nt":
            s.skipTest("맥 전용")
        with patched({"CUT": {"cut": False, "ask": lambda: False}}):
            old = signal.signal(signal.SIGTERM, M.on_signal)
            try:
                for _ in range(2):
                    os.kill(os.getpid(), signal.SIGTERM)
                    time.sleep(.01)      # 튀어나오면 여기서 시험이 깨진다
            finally:
                signal.signal(signal.SIGTERM, old)
            s.assertTrue(M.stopping())
            with s.assertRaises(M.Cut):
                M.checkpoint()

    def test_sizes(s):
        for t, n, w in (("3바이트", 3, True), ("1.2MB", 1200000, True), ("1.2 MB", 1258291, True), ("9MB", 3, False), ("글", 3, None)):
            s.assertIs(M.size_ok(t, n), w, t)


if __name__ == "__main__":
    try:
        unittest.main()
    finally:
        shutil.rmtree(STATE, ignore_errors=True)
