#!/usr/bin/env python3
"""test_kakao_list.py — javis_kakao.py 가 대화 목록에서 방을 찾아 여는 일의 시험 (TICKET=kakao-cysr-0102).

카톡 없이 돈다: 줄은 「몇째 줄」 만 가리키고(같은 줄을 붙들고 있어도 목록이 밀리면 딴 방이 된다 = 가장 나쁜 꼴),
물음마다 시계가 가고 정한 물음에서 목록이 움직인다. 우리 산 도구의 견본을 그대로 옮겼다. 방 이름은 모두 지어낸 것.
"""
import contextlib, importlib.util, io, os, random, sys, tempfile, threading, unittest
HERE = os.path.dirname(os.path.abspath(__file__)); T = os.environ.get("KK_MODULE") or os.path.join(os.path.dirname(HERE), "javis_kakao.py")
s = importlib.util.spec_from_file_location("kk", T); op = importlib.util.module_from_spec(s); s.loader.exec_module(op); kn = op
STATE = tempfile.mkdtemp(); os.environ["CYS_KAKAO_STATE"] = STATE; KEEP = [False]
MAIN=op.MAIN; SK,SN=0,int(os.environ.get('KK_STEP','9'))      # 긴 시험은 아홉에 하나만(KK_STEP=1 이면 모두)
class E:
    def __init__(s,role,**k): s.role=role; s.kids=[]; s.__dict__.update(k)
class World:
    def __init__(w,names,open_=(),bound='index',vis=12):
        w.L=[[i,n,'%d일'%(i%28)] for i,n in enumerate(names)]; w.wins=[[None,MAIN]]+[[None,n] for n in open_]; w.bound=bound; w.vis=vis; w.top=0
        w.n=0; w.reads=0; w.now=0.; w.hook={}; w.every=None; w.menu=None; w.opened=[]; w.front=False; w.locked=False; w.search=False; w.friends=False; w.menu_ok=True; w.first=op.OPEN_ITEM; w.press_works=True; w.lk=threading.RLock(); w.menubar=[]; w.wrong_title=None; w.folder=op.ALL; w.hands=99; w.stray=False; w.shown=0; w.full=None; w.head=['채팅']
    def pick(w,name):
        if w.folder==op.ALL: w.full=w.L
        w.folder=name; w.L=w.full if name==op.ALL else w.full[::5]
    def up(w,i): x=w.L.pop(i); x[2]='방금%d'%w.n; w.L.insert(0,x)                # 새 글이 온 방이 맨 위로
    def idx(w,name): return next(i for i,x in enumerate(w.L) if x[1]==name)
    def tick(w):
        w.n+=1; w.now+=.002; f=w.hook.pop(w.n,None)
        if f: f(w)
        if w.every: w.every(w)
def row(k): return E('AXRow',k=k)
def install(w):
    def title_of(k): return w.L[k][1] if k<len(w.L) else None
    def get(e,a):
        with w.lk:
            w.tick()
            if e=='app':
                if a=='AXWindows': return [E('AXWindow',win=x) for x in w.wins]
                if a=='AXFrontmost': return w.front
                if a=='AXMenuBar': return 'bar'
            if e=='bar': return [E('AXMenuBarItem',title='창',sub=1)]
            if a=='AXRole': return e.role
            if a=='AXTitle': return e.win[1] if hasattr(e,'win') else getattr(e,'title',None)
            if a=='AXDescription': return getattr(e,'desc',None)
            if a=='AXOrientation': return 'AXVerticalOrientation'
            if a=='AXVisibleRows': return [row(k) for k in range(w.top,min(len(w.L),w.top+w.vis+1))]      # 맨 아래 하나는 반만 걸친 줄
            if a=='AXRows': return [row(k) for k in range(len(w.L))] if e.role=='AXTable' else None
            if a=='AXChildren':
                if hasattr(e,'sub'): return [E('AXMenu',items=[E('AXMenuItem',title='채팅',bar=1)])]
                if hasattr(e,'items'): return e.items
                if e.role=='AXWindow':
                    if e.win[1]!=MAIN: return []
                    return [E('AXScrollArea',area=1)]+([E('AXTextField')] if w.search else [])+[E('AXButton',desc='검색')]
                if e.role=='AXScrollArea': return [E('AXScrollBar')]+([] if w.friends else [E('AXTable')])
                if e.role=='AXRow': return [E('AXCell',k=e.k)] if e.k<len(w.L) else None
                if e.role=='AXCell':
                    if title_of(e.k) is None: return None
                    m=[E('AXMenu',items=[E('AXMenuItem',title=w.first,k=w.menu[0],rid=w.menu[1])])] if w.menu and w.menu[0]==e.k else []
                    return [E('AXImage'),E('AXStaticText',k=e.k),E('AXStaticText',k=None,t=w.L[e.k][2])]+m
            return None
    def role_value(e):
        with w.lk:
            w.tick()
            if e.role=='AXStaticText' and e.k is not None: w.reads+=1
            return e.role,(title_of(e.k) if e.role=='AXStaticText' and e.k is not None else e.t if e.role=='AXStaticText' else None)
    def act(e,a):
        with w.lk:
            w.tick()
            if a=='AXShowMenu':
                w.shown+=1
                if w.menu_ok and w.top<=e.k<w.top+w.vis: w.menu=(e.k,w.L[e.k][0])
            if a=='AXCancel': w.menu=None
            if a=='AXPress' and w.menu:
                w.pressed_at=w.n
                rid=w.L[w.menu[0]][0] if w.bound=='index' else w.menu[1]; w.menu=None
                if w.press_works:
                    n=w.wrong_title or next(x[1] for x in w.L if x[0]==rid); w.opened.append(rid); w.wins.append([rid,n])
            return -25204
    def press(e):
        with w.lk:
            w.tick()
            if getattr(e,'bar',0): w.menubar.append('채팅'); w.friends=False; w.head=['채팅']; [w.wins.insert(0,[None,MAIN]) if not any(x[1]==MAIN for x in w.wins) else None]
            if getattr(e,'desc',None)=='검색': w.search=False
            return 0
    def span(e):
        with w.lk:
            w.tick(); return (100,74*w.vis) if e.role=='AXScrollArea' else (100+74*(e.k-w.top),74)
    def set_num(e,v):
        with w.lk: w.tick(); w.top=round(v*max(0,len(w.L)-w.vis))
    for k,v in dict(get=get,press=press,trusted=lambda:True,locked=lambda:w.locked,kakao_pids=lambda:[7],app_for=lambda p:'app').items(): setattr(kn,k,v)
    def sl(x): w.now+=x
    def index(e):
        with w.lk: w.tick(); return e.k
    op.wall=lambda:1000; op.typed=lambda x:w.stray; op.hands=lambda:w.hands(w) if callable(w.hands) else w.hands; op.header=lambda m:w.head; op.folder=lambda m:w.folder; op.choose=lambda m,n:w.pick(n)
    for k,v in dict(locked=lambda:w.locked,index=index,num=lambda b:w.top/max(1,len(w.L)-w.vis),role_value=role_value,act=act,span=span,set_num=set_num,equal=lambda a,b:a.win is b.win,set_true=lambda e,a:w.tick(),quick=lambda *a:None,clock=lambda:w.now,sleep=sl).items(): setattr(op,k,v)
def words(names):
    """산 도구와 같은 말로 — OPENED · STOP · 끝 코드(0 모두 열림 · 2 멈춤 · 3 사람이 쓰는 중)."""
    rc=0; k=None
    for n in names:
        try: k=k or op.Kakao(); was=k.open(n); print('OPENED','이미' if was else '새로',n)
        except op.Busy as e: rc=rc or 3; print('STOP',e)
        except op.Stop as e: rc=2; print('STOP',e)
    return rc
op.main=words
def write(p,x):
    with open(p,'w',encoding='utf-8') as f: f.write(x)
def slurp(p):
    with open(p,encoding='utf-8') as f: return f.read()
def drop():
    if os.path.exists(STATE+'/list.json'): os.unlink(STATE+'/list.json')
def run(w,*names):
    install(w); b=io.StringIO(); KEEP[0] or drop()
    with contextlib.redirect_stdout(b): rc=op.main(list(names))
    return rc,b.getvalue()
def base(n=300): return ['가짜방%03d'%i for i in range(n)]
class T(unittest.TestCase):
    def setUp(s):
        drop(); KEEP[0]=False
    def opened(s,w,*names): s.assertEqual([next(x[1] for x in w.L if x[0]==r) for r in w.opened],list(names))
    def test_open_far_row(s):
        w=World(base()); rc,o=run(w,'가짜방222'); s.assertEqual(rc,0,o); s.opened(w,'가짜방222')
    def test_many_reads_list_once(s):
        w=World(base()); rc,o=run(w,'가짜방222','가짜방003','가짜방150'); s.assertEqual(rc,0,o); s.opened(w,'가짜방222','가짜방003','가짜방150'); one=World(base()); run(one,'가짜방222'); s.assertLess(w.reads,one.reads+200)
    def test_already_open(s):
        w=World(base(),open_=['가짜방010']); rc,o=run(w,'가짜방010'); s.assertEqual((rc,w.opened),(0,[])); s.assertIn('이미',o)
    def stop(s,w,why,name='가짜방010',rc=2):
        r,o=run(w,name); s.assertEqual(r,rc,o); s.assertIn(why,o); s.assertEqual(w.opened,[])
    def test_same_name_twice(s): L=base(); L[290]='가짜방010'; s.stop(World(L),'room_name_count=2')
    def test_same_name_twice_window_open(s): L=base(); L[290]='가짜방010'; s.stop(World(L,open_=['가짜방010']),'room_name_count=2')
    def test_no_such(s): s.stop(World(base()),'room_name_count=0','없는 방')
    def test_new_friend_room_open_but_not_listed(s): w=World(base(),open_=['처음 친구']); rc,o=run(w,'처음 친구'); s.assertEqual((rc,w.opened),(0,[]),o)
    def test_exact_letters(s):
        for n in ('가짜방010 ',' 가짜방010','가짜방01','가짜방０１０'): s.stop(World(base()),'room_name_count=0',n)
    def test_dup_window(s): s.stop(World(base(),open_=['가짜방010','가짜방010']),'room_window_duplicate')
    def test_front(s): w=World(base()); w.front=True; s.stop(w,'kakao_in_front',rc=3)
    def test_slow_chat_tab_waited(s):
        """맥이 바빠 탭 이름이 12초 동안 안 읽힘 → 기다렸다 엶 · 끝내 안 읽히면 아무것도 안 엶."""
        for secs,want in ((12,(0,[222])),(1e9,(2,[]))):
            class Late(World):
                @property
                def head(w): return ['채팅'] if w.now>=secs else []
                @head.setter
                def head(w,v): pass
            w=Late(base()); rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened),want,o)
        s.assertIn('room_list_unavailable',o)
        class Came(World):      # 방을 연 뒤 맨 위를 다시 보려는데 탭 이름이 안 읽힘 → 기다리는 사이 사람이 카톡을 앞으로 부름 → 목록을 굴리지 않고 물러남(codex 여덟째)
            t=None
            @property
            def since(w):
                if w.opened and w.t is None: w.t=w.now
                return None if w.t is None else w.now-w.t
            @property
            def head(w): return ['채팅'] if w.since is None or w.since>=12 else []
            @head.setter
            def head(w,v): pass
            @property
            def front(w): return w.since is not None and w.since>=8
            @front.setter
            def front(w,v): pass
        w=Came(base()); install(w); moved=[]; real=op.set_num
        def sn(e,v): moved.append(v) if w.opened else None; return real(e,v)
        op.set_num=sn; k=op.Kakao()
        with s.assertRaises(op.Busy): k.open('가짜방222')
        s.assertEqual(w.opened,[222]); s.assertLessEqual(len(moved),1,moved)      # 하나 = 굴린 자리를 되돌리는 것
    def test_person_comes_front_right_after_open(s):
        """방을 열자마자 사람이 카톡을 앞으로 부름 → 목록을 굴리지 않고 물러남 · 다시 부르면 목록을 처음부터 세어 쌍둥이를 앎(Fable 마지막)."""
        class Came(World):
            hold=True
            @property
            def front(w): return bool(w.opened) and w.hold
            @front.setter
            def front(w,v): pass
        w=Came(base(80)); install(w); moved=[]; real=op.set_num; op.set_num=lambda e,v:(moved.append(v) if w.opened else None,real(e,v))[1]; k=op.Kakao()
        with s.assertRaises(op.Busy): k.open('가짜방002')
        s.assertEqual(w.opened,[2]); s.assertLessEqual(len(moved),1,moved); w.hold=False; w.L.insert(0,[999,'가짜방002','방금'])
        with s.assertRaisesRegex(op.Stop,'room_name_count=2'): k.open('가짜방002')
    def test_person_folder_and_scroll_left_alone(s):
        """방을 열자마자 사람이 카톡을 앞으로 부르고 폴더를 고름 → 스크롤도 폴더도 되돌리지 않음(codex 열째). 뒤로 간 뒤라도 사람이 고른 폴더는 그대로."""
        for stay in (True,False):
            class Came(World):
                seen=0
                @property
                def front(w):
                    if not w.opened: return False
                    w.seen+=1
                    if w.seen==1: w.pick('안읽음 폴더'); return True
                    return stay
                @front.setter
                def front(w,v): pass
            w=Came(base()); w.pick('일터 폴더'); install(w); moved=[]; real=op.set_num; op.set_num=lambda e,v:(moved.append(v) if w.opened else None,real(e,v))[1]; k=op.Kakao()
            with s.assertRaises(op.Busy): k.open('가짜방222')
            s.assertEqual(w.folder,'안읽음 폴더')
            if stay: s.assertEqual(moved,[])
        class Came2(World):
            hold=True
            @property
            def front(w): return bool(w.opened) and w.hold
            @front.setter
            def front(w,v): pass
        w=Came2(base()); w.pick('일터 폴더'); install(w); k=op.Kakao()
        with s.assertRaises(op.Busy): k.open('가짜방222')
        s.assertEqual(w.folder,op.ALL); w.hold=False; k.open('가짜방010'); s.assertEqual(w.folder,op.ALL)      # 사람이 「전체」 로 둔 것을 다음 방이 덮지 않음
    def test_failed_last_check_drops_disk_memo(s):
        m=s.memo(); run(World(base()),'가짜방222'); s.assertTrue(os.path.exists(m))
        class Came(World):
            @property
            def front(w): return bool(w.opened)
            @front.setter
            def front(w,v): pass
        w=Came(base()); rc,o=run(w,'가짜방010'); s.assertEqual(rc,3,o); s.assertFalse(os.path.exists(m))
    def test_slow_kakao_asked_again(s):
        class Slow(World):
            until=0
            @property
            def front(w): return None if w.now<w.until else False
            @front.setter
            def front(w,v): pass
        w=Slow(base()); w.until=12; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened),(0,[222]),o)
        w=Slow(base()); w.until=1e9; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened),(2,[]),o); s.assertIn('front_unknown',o); s.assertLess(w.now,60)
    def test_locked(s): w=World(base()); w.locked=True; s.stop(w,'screen_locked')
    def test_locked_window_open(s): w=World(base(),open_=['가짜방010']); w.locked=True; s.stop(w,'screen_locked')
    def test_first_item_other(s): w=World(base()); w.first='채팅방 나가기'; s.stop(w,'first_item')
    def test_no_menu(s): w=World(base()); w.menu_ok=False; s.stop(w,'no_menu')
    def test_press_dead(s): w=World(base()); w.press_works=False; s.stop(w,'pressed_no_window')
    def test_wrong_title_told(s): w=World(base()); w.wrong_title='딴방'; rc,o=run(w,'가짜방010'); s.assertEqual(rc,2); s.assertIn('wrong_room',o)
    def memo(s):
        drop(); KEEP[0]=True; return STATE+'/list.json'
    def test_memo_reused_and_private(s):
        m=s.memo(); w=World(base()); run(w,'가짜방222'); s.assertEqual(os.stat(m).st_mode&0o777,0o600); s.assertNotIn('가짜방',slurp(m))
        v=World(base()); rc,o=run(v,'가짜방150'); s.assertEqual(rc,0,o); s.opened(v,'가짜방150'); s.assertLess(v.reads,190)
    def test_memo_same_name_by_rename(s):
        """기억이 살아 있는 사이 다른 방이 같은 이름으로 바뀜(줄 수는 그대로): 연다면 반드시 처음 본 그 방. 그 방에 새 글이 왔으면 목록을 새로 읽어 둘인 것을 안다."""
        for k in (3,140,148,152,290): s.memo(); run(World(base()),'가짜방222'); w=World(base()); w.L[k][1]='가짜방150'; rc,o=run(w,'가짜방150'); s.assertEqual((rc,w.opened),(0,[150]) if k in (140,290) else (2,[]),(k,o))      # 눈에 띄면 새로 읽고 멈춤 · 멀리 있어 안 보이면 처음 본 그 방
        s.memo(); run(World(base()),'가짜방222'); w=World(base()); w.L[3][1]='가짜방150'; w.up(150); s.stop_only(w,'room_name_count=2','가짜방150')
    def test_second_pushes_first_out_of_top(s):
        """첫 방이 39째 줄에 있다가 둘째 방이 맨 위로 오며 40줄 밖으로 밀림(codex 01-01 재현)."""
        B=base()[:100]; ref=World(B); run(ref,'가짜방001')
        for at in range(60+11*SK,ref.n,11*SN):
            for first in (0,1,38,39,40,41): L=list(B); L[first]='가짜방X'; L[90]='가짜방X'; w=World(L); w.hook[at]=lambda w:w.up(next(i for i,x in enumerate(w.L) if x[0]==90)); rc,o=run(w,'가짜방X'); s.assertEqual((rc,w.opened),(2,[]),(at,first,o))
    def test_room_removed_while_reading(s):
        """읽는 사이 위쪽 방 하나가 사라지면(나감) 줄이 당겨져 다음 화면의 첫 줄을 건너뛴다 → 거기 있던 같은 이름을 놓치면 안 됨."""
        B=base()[:60]; ref=World(B); run(ref,'가짜방001')
        for at in range(40+7*SK,ref.n//2,7*SN):
            for second in range(11,40): L=list(B); L[8]='가짜방X'; L[second]='가짜방X'; w=World(L); w.hook[at]=lambda w:w.L.pop(3); rc,o=run(w,'가짜방X'); s.assertEqual((rc,w.opened),(2,[]),(at,second,o))
    def test_other_window_with_ours_is_wrong(s):
        w=World(base()); install(w); real=op.act
        def act(e,a): real(e,a); a=='AXPress' and w.wins.append([7,'딴방'])
        op.act=act; b=io.StringIO()
        with contextlib.redirect_stdout(b): rc=op.main(['가짜방010'])
        s.assertEqual(rc,2); s.assertIn('wrong_room',b.getvalue())
    def test_arrivals(s):
        A=op.arrivals; o=list('abcdef'); s.assertEqual(A(o,list('abc')),[]); s.assertEqual(A(o,list('eab')),['e']); s.assertEqual(A(o,list('feab')),['f','e']); s.assertEqual(A(list('xabcx'),list('xxab')),['x']); s.assertEqual(A(o,list('bacd')),['b']); s.assertIsNone(A(o,list('xyz'))); B=['A']+['b%d'%i for i in range(60)]; s.assertIsNone(A(B,['m%d'%i for i in range(39)]+['A'])); s.assertEqual(A(B,['m1','A','A','b0']),['m1','A'])      # codex 2R: 둘째 A 가 올라온 뒤 다른 방 39개가 더 올라와 첫 A 를 밀어냄
    def test_memo_other_count_or_old_thrown(s):
        s.memo(); run(World(base()),'가짜방222'); L=base()+['가짜방150']; v=World(L); s.stop_only(v,'room_name_count=2','가짜방150')      # 그사이 같은 이름 방이 새로 생김
        run(World(base()),'가짜방222'); v=World(base()); install(v); op.wall=lambda:1000+700; b=io.StringIO()
        with contextlib.redirect_stdout(b): op.main(['가짜방150'])
        s.assertGreater(v.reads,300)
    def stop_only(s,w,why,name): rc,o=run(w,name); s.assertEqual((rc,w.opened),(2,[]),o); s.assertIn(why,o)
    def test_memo_zero_reads_again(s): s.memo(); run(World(base()),'가짜방222'); L=base(); L[7]='새 이름'; v=World(L); rc,o=run(v,'새 이름'); s.assertEqual(rc,0,o); s.opened(v,'새 이름')
    def test_memo_locked_window_open(s): s.memo(); run(World(base()),'가짜방222'); w=World(base(),open_=['가짜방010']); w.locked=True; s.stop(w,'screen_locked')
    def test_every_row_of_a_page(s):
        for k in range(140,160): w=World(base()); rc,o=run(w,'가짜방%03d'%k); s.assertEqual(rc,0,o); s.opened(w,'가짜방%03d'%k)
    def test_half_row_not_used(s):
        w=World(base()); w.hook[1]=lambda w:None; install(w); k=op.Kakao(); t=k.table(); k.read(t)
        k.page=lambda t,i,n,pg=k.page:(setattr(w,'top',138),{x:row(x) for x in range(138,151)})[1]      # 150째 줄이 맨 아래에 반만 걸친 채 잡힌 꼴
        s.assertIsNone(k.where(t,'가짜방150',150))
    def test_memo_broken_file(s): write(s.memo(),'{깨짐'); w=World(base()); rc,o=run(w,'가짜방222'); s.assertEqual(rc,0,o)
    def test_scroll_put_back(s):
        for n in ('가짜방222','없는 방'): w=World(base()); w.top=37; run(w,n); s.assertEqual(w.top,37)
    def test_short_list_no_bar(s): w=World(base(5)); rc,o=run(w,'가짜방003'); s.assertEqual(rc,0,o)
    def test_search_closed_first(s): w=World(base()); w.search=True; rc,o=run(w,'가짜방010'); s.assertEqual(rc,0,o); s.assertFalse(w.search)
    def test_folder_filtered_hides_second(s):
        """폴더로 걸러진 목록에는 같은 이름이 하나만 보임 → 전체로 바꿔 둘인 것을 알고 멈춤 · 사람이 고른 폴더로 되돌림."""
        L=base(); L[10]='가짜방X'; L[211]='가짜방X'; w=World(L); w.pick('일 폴더'); rc,o=run(w,'가짜방X'); s.assertEqual((rc,w.opened,w.folder),(2,[],'일 폴더'),o); s.assertIn('room_name_count=2',o)
    def test_folder_back_after_open(s): w=World(base()); w.pick('안읽음 폴더'); rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened,w.folder),(0,[222],'안읽음 폴더'),o)
    def test_folder_cannot_change(s):
        w=World(base()); w.pick('일 폴더'); install(w); op.choose=lambda m,n:None; b=io.StringIO()
        with contextlib.redirect_stdout(b): rc=op.main(['가짜방010'])
        s.assertEqual((rc,w.opened),(2,[])); s.assertIn('layout_changed folder',b.getvalue())
    def test_no_folder_feature(s): w=World(base()); w.folder=None; rc,o=run(w,'가짜방222'); s.assertEqual(rc,0,o)
    def test_other_tab_with_table(s): w=World(base()); w.head=['오픈채팅']; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.menubar),(0,['채팅']),o)
    def test_memo_not_used_when_window_open(s): s.memo(); run(World(base()),'가짜방222'); w=World(base(),open_=['가짜방150']); w.L[3][1]='가짜방150'; s.stop_only(w,'room_name_count=2','가짜방150')
    def test_killed_with_menu_up(s):
        w=World(base()); install(w); g=kn.get
        def get(e,a):
            if a=='AXTitle' and getattr(e,'rid',None) is not None: raise SystemExit(143)
            return g(e,a)
        kn.get=get; w.top=30
        with s.assertRaises(SystemExit), contextlib.redirect_stdout(io.StringIO()): op.main(['가짜방222'])
        s.assertIsNone(w.menu); s.assertEqual((w.opened,w.top),([],30))
    def test_typing_no_menu(s):
        """손이 계속 닿아 있으면 메뉴를 한 번도 안 띄우고 끝 코드 3."""
        w=World(base()); w.hands=.1; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened,w.shown),(3,[],0),o); s.assertIn('person_typing',o)
    def test_typing_then_rests(s): w=World(base()); w.hands=lambda w:99 if w.now>20 else .1; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened,w.shown),(0,[222],1),o)
    def test_typing_starts_just_before_menu(s):
        """쉬는 것을 본 뒤 줄을 찾는 사이 치기 시작함 → 메뉴 바로 앞에서 다시 보고 안 띄움."""
        w=World(base()); c=[0]
        def h(w): c[0]+=1; return 99 if c[0]==1 else .1
        w.hands=h; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.shown),(3,0),o)
    def test_menu_idle_cannot_be_lowered(s):
        os.environ['KS_MENU_IDLE']='0'; s.addCleanup(os.environ.pop,'KS_MENU_IDLE'); w=World(base()); w.hands=1; s.assertEqual(run(w,'가짜방222')[0],3); s.assertEqual(w.shown,0)
    def test_typing_starts_while_menu_comes(s):
        w=World(base()); w.menu_ok=False; w.hands=lambda w:.1 if w.shown else 99; rc,o=run(w,'가짜방222'); s.assertEqual((rc,w.opened,w.shown),(3,[],1),o)
    def test_folder_unknown_stops_untouched(s): w=World(base()); w.folder='?'; w.pick=lambda n:s.fail('폴더를 바꿈'); w.stop=1; rc,o=run(w,'가짜방010'); s.assertEqual((rc,w.opened),(2,[])); s.assertIn('layout_changed folder',o)
    def test_memo_twin_with_same_fingerprint(s):
        """기억이 산 사이 다른 방이 이름과 날짜까지 같아짐(Fable 재검토) → 먼저 보인 쪽을 열지 않고 새로 읽어 둘인 것을 안다."""
        for k in (147,153,20): s.memo(); run(World(base()),'가짜방222'); w=World(base()); w.L[k][1]='가짜방150'; w.L[k][2]=w.L[150][2]; s.stop_only(w,'room_name_count=2','가짜방150')
        s.memo(); run(World(base()),'가짜방222'); w=World(base()); w.L[20][1]='가짜방150'; w.L[20][2]=w.L[150][2]; w.up(150); s.stop_only(w,'room_name_count=2','가짜방150')
    def test_memo_first_room_gone_far_and_twin_in_sight(s):
        """처음 본 방은 멀리 밀려나 안 보이고 눈에 띄는 줄에는 이름만 같은 다른 방 → 지문이 달라 새로 읽고 둘인 것을 안다(지문만이 막는 꼴 · 01-01 23:4x 망가뜨린 판이 살아남아 더함)."""
        for k in (5,20,149): s.memo(); run(World(base()),'가짜방222'); w=World(base()); w.L.insert(230,w.L.pop(150)); w.L[k][1]='가짜방150'; s.stop_only(w,'room_name_count=2','가짜방150'); s.assertEqual(w.opened,[])
    def test_chatty_room_opens(s):
        """안 읽은 수가 쉴 새 없이 오르는 방도 연다(방금 읽은 목록에서는 이름으로 충분)."""
        w=World(base()); w.every=lambda w:w.L[w.idx('가짜방010')].__setitem__(2,'%d'%w.now); rc,o=run(w,'가짜방010'); s.assertEqual((rc,w.opened),(0,[10]),o)
    def test_twin_comes_after_reading(s):
        """방금 읽은 목록에서도: 읽은 뒤에 같은 이름의 새 방이 맨 위에 생김(2일 재검토의 굵음) → 그 새 방은 어느 때에도 안 열림(마지막 확인의 물음 다섯 = 1ms 쯤의 틈만 · 메뉴가 방에 묶이면 0)."""
        for i in (0,2,4):
            for bound in ('index','room'):
                L=base(80); ref=World(L,bound=bound); run(ref,L[i]); gap=ref.pressed_at; bad=[]
                for at in sorted(set(range(max(1,gap-260),gap-30,9))|set(range(gap-30,gap+4))):
                    w=World(L,bound=bound); w.hook[at]=lambda w:w.L.insert(0,[999,L[i],'방금']); rc,o=run(w,L[i])
                    if 999 in w.opened: bad.append(at-gap)
                s.assertTrue(set(bad)<=(set(range(-4,1)) if bound=='index' else set()),(i,bound,bad))
    def test_twin_in_sight_and_first_pushed_off_page(s):
        """읽은 뒤 이름만 같은 새 방이 맨 위에 생기고 처음 본 방은 안 보이는 쪽으로 밀림(codex 가 재현) → 열고 나서 새로 세어 둘인 것을 알고 · 그 창을 닫고 멈춤 = 보낼 수 없음."""
        for bound in ('index','room'):
            L=base(80); ref=World(L,bound=bound); run(ref,L[2]); gap=ref.pressed_at; hit=0; shut=[]; real=op.Kakao.close; op.Kakao.close=lambda k,n:shut.append(n); s.addCleanup(setattr,op.Kakao,'close',real)
            for at in range(max(1,gap-200),gap-5,3):
                w=World(L,bound=bound)
                def mv(w): w.L.insert(40,w.L.pop(2)); w.L.insert(0,[999,L[2],'방금'])
                w.hook[at]=mv; rc,o=run(w,L[2]); hit+=999 in w.opened
                if 999 in w.opened: s.assertEqual(rc,2,(at-gap,o)); s.assertIn('room_name_count=2',o); s.assertEqual(shut,[L[2]],'연 창을 안 닫음'); shut.clear()
            s.assertGreater(hit,0,'이 시험이 그 꼴을 못 만듦')
    def test_twin_with_same_marks_found_after_open(s):
        """읽은 뒤 생긴 새 방이 이름과 표시값까지 같고 처음 방은 안 보이게 밀림(codex 재검토) → 연 뒤 맨 위를 다시 봐서 앎."""
        for far,was in ((30,2),(40,60)):      # 처음 방이 맨 위 40줄 밖까지 밀리려면 그 몇 초에 방 서른 몇 개에 새 글이 와야 함 = 이 시험 밖(남는 틈)
            L=base(80); ref=World(L); run(ref,L[was]); gap=ref.pressed_at; hit=0; real=op.Kakao.close; op.Kakao.close=lambda k,n:0; s.addCleanup(setattr,op.Kakao,'close',real)
            for at in range(max(1,gap-200),gap-5,3):
                w=World(L)
                def mv(w): x=w.L.pop(was); w.L.insert(far,x); w.L.insert(0,[999,L[was],x[2]])
                w.hook[at]=mv; rc,o=run(w,L[was]); hit+=999 in w.opened
                if 999 in w.opened: s.assertEqual(rc,2,(was,at-gap,o))
            if was==2: s.assertGreater(hit,0,'이 시험이 그 꼴을 못 만듦')
    def test_half_read_top_counts_again(s):
        """연 뒤 맨 위를 다시 볼 때 일부만 읽힘 → 하나뿐이라 믿지 않고 전체를 다시 셈(codex 셋째)."""
        w=World(base()); install(w); k=op.Kakao(); real=k.looks; n=[0]; full=k.read; k.read=lambda t:(n.__setitem__(0,n[0]+1),full(t))[1]
        k.looks=lambda t,lo,hi,m:dict(list(real(t,lo,hi,m).items())[:10]) if hi==op.TOP and w.opened else real(t,lo,hi,m)
        try: k.open('가짜방150')
        except op.Stop: pass
        s.assertGreaterEqual(n[0],2)
    def test_second_room_window_already_open_counted_now(s):
        """한 번에 여러 방: 첫 방 일이 길어진 사이 둘째 방과 이름이 같은 방이 생기고 그 창이 열려 있음(Fable) → 옛 목록으로 세지 않음."""
        w=World(base()); install(w); k=op.Kakao(); k.open('가짜방222'); w.now+=60; w.L.insert(0,[999,'가짜방150','방금']); w.wins.append([999,'가짜방150'])
        with s.assertRaisesRegex(op.Stop,'room_name_count=2'): k.open('가짜방150')
    def test_read_cut_by_person_leaves_no_half_memo(s):
        """기억에서 시작해 새로 읽다가 사람이 카톡을 앞으로 부름 → 그 방만 나중에 · 다음 방은 처음부터 바르게 셈(반쪽 기억이면 0 으로 셈)."""
        s.memo(); run(World(base()),'가짜방222'); w=World(base()); install(w); k=op.Kakao(); w.L[7][1]='새 이름'; real=k.read
        def cut(t): raise op.Busy('kakao_in_front')
        k.read=cut
        with s.assertRaises(op.Busy): k.open('새 이름')
        k.read=real; k.open('가짜방150'); s.opened(w,'가짜방150')
    def test_batch_list_gets_old(s):
        """한 번 읽은 목록으로 여러 방을 여는 사이 오래되면 지문까지 본다."""
        w=World(base()); install(w); k=op.Kakao(); k.open('가짜방222'); w.now+=60; w.L[147][1]='가짜방150'; w.L[147][2]=w.L[150][2]
        with s.assertRaises(op.Stop): k.open('가짜방150')
        s.assertEqual(w.opened,[222])
        w=World(base()); install(w); k=op.Kakao(); k.open('가짜방222'); w.now+=60; w.L.insert(230,w.L.pop(150)); w.L[149][1]='가짜방150'      # 처음 본 방은 멀리 가고 이름만 같은 방이 그 자리에
        with s.assertRaises(op.Stop): k.open('가짜방150')
        s.assertEqual(w.opened,[222])
    def test_stray_input_told(s): w=World(base()); w.stray=True; w.hands=lambda w:.5 if w.opened else 99; rc,o=run(w,'가짜방222'); s.assertEqual(rc,2); s.assertIn('stray_input',o)
    def test_draft_left_earlier_is_not_stray(s): w=World(base()); w.stray=True; rc,o=run(w,'가짜방222'); s.assertEqual(rc,0,o)
    def test_friends_tab(s): w=World(base()); w.friends=True; rc,o=run(w,'가짜방010'); s.assertEqual(rc,0,o); s.assertEqual(w.menubar,['채팅'])
    def test_main_closed(s): w=World(base()); w.wins=[]; rc,o=run(w,'가짜방010'); s.assertEqual(rc,0,o)
    def test_unreadable_row(s):
        w=World(base()); w.L[200][1]=None; s.stop(w,'list_moving')
    def test_second_same_name_moves_up_while_reading(s):
        """읽는 사이 아래쪽의 같은 이름 방이 맨 위로 와서 한 번도 못 읽히는 꼴 → 하나로 세면 안 된다."""
        for at in range(20+7*SK,2200,7*SN):
            L=base(); L[10]='가짜방X'; L[280]='가짜방X'; w=World(L); w.hook[at]=lambda w:w.up(280 if w.L[280][1]=='가짜방X' else 5); rc,o=run(w,'가짜방X'); s.assertEqual((rc,w.opened),(2,[]),(at,o))
    def test_move_at_every_step(s):
        """어느 물음에서 목록이 밀려도 다른 방은 열리지 않는다(메뉴가 줄 번호에 묶인 꼴과 방에 묶인 꼴 둘 다)."""
        good=0; bad=[]; runs=0; 
        for bound in ('index','room'):
            ref=World(base(80),bound=bound); run(ref,'가짜방045'); total=ref.n; gap=ref.pressed_at
            for at in sorted(set(range(1+SK,total+1,SN))|set(range(gap-25,gap+6))):      # 누름 둘레는 모든 조각이 봄
                for mv in (lambda w:w.up(w.idx('가짜방045')),lambda w:w.up(70),lambda w:w.L.pop(3),lambda w:w.L.insert(0,[999,'새 방','방금'])):
                    w=World(base(80),bound=bound); w.hook[at]=mv; rc,o=run(w,'가짜방045'); runs+=1; names=[next((x[1] for x in w.L if x[0]==r),'?') for r in w.opened]
                    if any(n!='가짜방045' for n in names): bad.append((bound,at-gap)); s.assertIn('wrong_room',o,(at,bound)); s.assertEqual(rc,2)
                    elif rc==0: good+=1
        print('\n  밀림 %d번 · 맞게 엶 %d · 다른 방 %d(모두 누르는 바로 그 물음 · wrong_room 으로 멈춤)'%(runs,good,len(bad)))
        s.assertTrue(all(b[0]=='index' and -2<=b[1]<=0 for b in bad),bad)      # 이름을 읽은 뒤 나머지 글을 읽고 누르기까지(물음 셋)의 틈에서만 · 이름이 달라 창 이름으로 가려 멈춤 · 같은 이름이 끼어드는 것은 아래 시험(틈 다섯) · 메뉴가 방에 묶이면 0
    def test_busy_list(s):
        """계속 새 글이 오는 목록: 열거나 멈추거나 둘 중 하나이고 다른 방은 0."""
        rnd=random.Random(7+SK); res=[0,0]
        for k in range(SK,60,SN):
            w=World(base(200)); p=rnd.choice((.0005,.002,.01))
            def ev(w,p=p):
                if rnd.random()<p: w.up(rnd.randrange(len(w.L)))
            w.every=ev; rc,o=run(w,'가짜방100'); names=[next(x[1] for x in w.L if x[0]==r) for r in w.opened]; s.assertTrue(all(n=='가짜방100' for n in names) or 'wrong_room' in o,o); res[rc==0]+=1
        print('\n  바쁜 목록 · 엶 %d · 멈춤 %d'%(res[1],res[0]))
if __name__=='__main__': unittest.main(verbosity=1)
