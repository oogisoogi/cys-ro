#!/usr/bin/env python3
"""(1.1.24 · skydive-1a) 뽑기 한 벌 게이트 자료 — 파이썬 참조판(src/screen1a/extract_ref.py)의 출력을 src/testdata/screen1a_extract_parity.json 으로 낸다.
쓰는 법: python3 -B src/screen1a/parity_gen.py [--check]   (--check = 파일과 다르면 rc 1 · cargo 시험 screen1a::parity 가 Rust 판을 같은 파일에 댐)"""
import importlib.util, json, os, sys
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location("extract_ref", os.path.join(ROOT, "src/screen1a/extract_ref.py"))
X = importlib.util.module_from_spec(spec); spec.loader.exec_module(X)
OUT = os.path.join(ROOT, "src/testdata/screen1a_extract_parity.json")
ROWS = [[f"품목-{i:02d}", str((i * 7919) % 100000 + 1000)] for i in range(1, 41)]
CMDS = [
    "편집 창의 메모 입력칸에 「주일 예배 준비 확인 123」 을 입력하라.", "편집 창 메모 입력칸에 주일 예배 준비 확인 123이라고 적어 줘",
    "메모장 열어서 주일 예배 준비 확인 123이라고 적어줘", "설정 창의 고급 탭으로 가서 테마를 「어둡게」 로 바꿔라.", "설정 창 고급 탭에서 테마를 어둡게로 바꿔 줘",
    "설정에서 테마 어둡게로 바꿔줘", "표 창에서 품목-17 의 값을 찾아 옮김 창의 입력칸에 적고 저장 단추를 눌러라.", "표 창에서 품목 17 값을 찾아서 옮김 창 입력칸에 적어 줘",
    "표에서 품목 십칠 값 찾아서 옮김 창에 적어줘", "원본 입력칸에서 값을 읽어 대상 입력칸에 「새 값」이라고 적어", "메모 입력칸에 123 적어 줘",
    "표 창에서 품목 17 값을 찾아서 메모 입력칸에 적어 줘", "표 창에서 품목-17 값을 찾아 메모 입력칸에 적어 줘", "표 창에서 품목-17 값을 찾아 새 문서에 적어 줘",
    "무제 창에 「가나다」 라고 적어", "검색 칸으로 「가나다」 넣어 줘", "검색칸 「가나다」 적어", "제목칸은 「가나다」 라고 적어", "입력창에 「가나다」 적어",
    "검색창에 「가나다」 넣어", "무제2 창에 「가나다」 라고 적어", "「가나다」 라고 적어", "「가나다」 7쪽 보고 적어", "12월 25일 「가나다」 적어", "메모 입력칸에 １２３ 적어 줘", "창에 「가나다」 라고 적어",
    # 0번 덧(master 13:48 ③): 빈 글 · 따옴표 짝 어긋남 · 아주 긴 글 · 이모지 · 조합 중 자모
    "", " ", "「", "」", "「」", "「가나다", "가나다」 적어", "\"가나다' 적어", "「가「나」다」 적어", "'' 적어", "에 라고 적어", "를 로 바꿔", "을 「」로 바꿔",
    "메모 입력칸에 " + "가나다라 " * 800 + "이라고 적어", "「" + "품목-17 " * 600 + "」", "번호 " + "1" * 3000 + " 적어",
    "메모 입력칸에 「🙂 예배 👍」 적어", "🙂🙂 메모 입력칸에 123 적어", "메모 입력칸에 ㅈㅜㅇ일 예배라고 적어", "메모 입력칸에 「주이ㄹ 예배」 적어", "ㄱ", "ㅏㅏ 1 2 3",
    "새 문서에\t가나다라고\n적어", "새 문서에\u3000가나다\u3000라고\u3000적어", "품목\u001c17 값", "a-1 b 2 품목-0 품목--3", "값을 「x」로 바꿔 그리고 y로 바꿔",
    "「제목 칸」에 「가나다」 적어", "「제목 칸」 으로 「가나다」 넣어", "제목 칸에서 「가나다」 라고 고쳐 적어", "새 문서에, 제목 칸 가나다라고 적어", "제목 칸에서 보기 좋게 「가나다」 적어",
    "제목 칸에서 「읽어」 라고 적어", "검색 창에 「가나다」 적어", "비고란 「가나다」 적어", "제목란에 「가나다」 적어", "새 문서에 「가나다」 를 적어", "이 창에 「가나다」 적어", "지금 창에 「가나다」 적어",
    "새 문서 창에 「가나다」 적어", "파란 글씨로 「가나다」 적어", "새 문서에 가나다라고 적어", "원본 입력칸에서 값을 읽어 「새 값」 이라고 적어", "「가나다」 쓰고 17도 적어", "17이라고 적어", "새 문서에 35623 입력해",
    "열고 열어서 에다가 에다 에서 ,가나다 라고 써", "탭에 탭에서 칸으로 칸의 란은 창이", "가란에 「x」 적어", "입력칸입력칸에 x라고 입력해", "에서에서에 x라고 쓰",
]
import random
_R = random.Random(1219)   # 씨앗 고정 — 손으로 짠 되짚기가 갈리기 쉬운 조각을 섞은 명령 600개
FRAG = ["메모", "입력칸", "칸", "창", "탭", "란", "에", "에서", "에다", "에다가", "의", "으로", "로", "을", "를", "은", "이", "라고", "적어", "써", "쓰", "입력", "입력해", "넣어", "붙여", "바꿔",
        "읽어", "찾아", "보고", "옮겨", "열어서", "열고", "「", "」", "\"", "'", ",", " ", "  ", "\t", "품목", "-", "17", "123", "１２", "12월", "25일", "가나다", "파란", "이", "지금", "문서", "새", "무제", "🙂", "ㅈ", "ㅏ", "\u3000", "제목", "검색", "비고"]
RAND = ["".join(_R.choice(FRAG) for _ in range(_R.randint(1, 14))) for _ in range(600)]
CASES = [  # (명령, 칸, 쓸 글, writable(창,요소) 또는 None, 계획 창, 창 제목들)
    (c, lab, lit, w, pw, ti) for c in CMDS
    for (lab, lit, w, pw, ti) in [("메모 입력칸", "123", None, None, []), ("본문", "가나다", ["W1", "본문"], "W1", ["무제"]), ("본문", "35623", ["W1", "본문"], "W2", []),
                                  ("메모 입력칸", "주일 예배 준비 확인 123", ["W1", "메모 입력칸"], "W1", [""]), ("대상 입력칸", "새 값", None, None, [])]
]
CONF = [("메모 입력칸", "123", ["W1", "메모 입력칸"], "W1", []), ("본문", "가나다", ["W1", "본문"], "W1", ["무제"]), ("본문", "17", ["W1", "본문"], "W1", ["문서"])]
CASES += [(c,) + CONF[i % len(CONF)] for i, c in enumerate(RAND)]
def run():
    out = []
    for c, lab, lit, w, pw, ti in CASES:
        out.append(dict(cmd=c, label=lab, lit=lit, writable=w, plan_win=pw, titles=ti,
                        values=X.values(c), tags=X.lookup_tags(c), targets=X.targets(c), sources=X.sources(c), fields=X.field_words(c, ti), norm=X.N(c),
                        value_ok=X.value_ok(lit, c, dict(ROWS)), target_ok=X.target_ok(lab, c, tuple(w) if w else None, pw, ti)))
    return dict(rows=ROWS, cases=out)
if __name__ == "__main__":
    d = json.dumps(run(), ensure_ascii=False, indent=0, sort_keys=True) + "\n"
    if "--check" in sys.argv:
        same = os.path.exists(OUT) and open(OUT, encoding="utf-8").read() == d
        print("parity fixture", "same" if same else "DIFFERENT"); sys.exit(0 if same else 1)
    open(OUT, "w", encoding="utf-8").write(d); print("wrote", OUT, len(d))
