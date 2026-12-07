# DESIGN-N7 — feed.jsonl 끊긴 끝 줄이 피드를 지우지 않게 (TICKET=cysr-1122-v0154-restore)

- 근거: 판정표 N7 · 부록 D2 D2-5 / §4-2 · 원작자 노트 알려진 결함 b4a0fb97279b(원작자 미수리) · 기준 `de50011f7`.
- 결함 ⑴ `state.rs` `Daemon::new` 복원이 `if let Ok(content) = read_to_string(feed.jsonl)` — 끊긴 자리가 UTF-8 글자 중간이면
  `InvalidData` → 복원 0건 · 압축 재기록 안 함 · 로그 0줄(재시작마다 반복 = 승인 카드 포함 피드 전체 소실).
  ⑵ `persist_feed_item` 이 끝 줄바꿈 없이 끊긴 꼬리 뒤에 그대로 append → 다음 정상 줄이 끊긴 조각에 붙어 파싱 불가(복원 안 됨).
  ⑶ 쓰기·fsync 실패를 `let _ =` 로 버림(조용함).

## 바꾸는 것
1. 복원: `std::fs::read` 로 바이트 → `\n` 으로 쪼갬(끝 `\r` 제거 = 종전 `lines()` 와 같음) → 줄마다 `String::from_utf8_lossy` 로 파싱 시도.
   파싱 불가 줄도 그 손실 허용 디코드 결과(깨진 바이트만 U+FFFD)로 `unparsed` 보존·재기록(U10).
   ★부록 D2 안(「바이트 그대로 보존」)에서 바꿈 — 실측: 깨진 바이트를 그대로 두면 파일이 영영 UTF-8 이 아니어서
   `javis_cycle_verifier.read_feed_records`(엄격 utf-8 텍스트 열기 · 줄 try 는 json 만 감쌈)가 UnicodeDecodeError 로 매번 터지고,
   `javis_teamtoken` 도 「판독 실패」. 손실 허용 재기록 뒤 **cycle_verifier 는 정상 판독**(scratchpad n7py 실측) ·
   **teamtoken 은 여전히 `(None, '1행 해석 불가')`**(988 실측 · `javis_teamtoken.py:765-773` = 마지막 조각 밖 파싱 불가 줄 하나면 전체 판독 불가) —
   U10(파싱 불가 줄 보존) 이래 원래 동작이라 회귀 아님 · 손실 허용을 고른 근거는 cycle_verifier 쪽으로만 성립.
   읽기 실패가 NotFound 가 아니면 stderr 1줄.
2. append: `feed_persist_lock` 안에서 파일을 read+append 로 열고, 길이>0 ∧ 마지막 바이트 ≠ `\n` 이면 `\n` 을 줄 앞에 붙여 **한 번의 write_all**.
   마지막 바이트 확인이 잠금 안이라 다른 appender 와 끼어들지 않는다.
3. 열기·쓰기·fsync 실패 = stderr 1줄(내용 없이 사유만).

## 안 바꾸는 것
- 파싱 규칙(종결 상태 승리 · last-wins) · U10 재시작 정리 · 보존 한도 · 압축 재기록 순서(unparsed 먼저) · 파일 이름·형식.
- 정상 파일 왕복: **created_at 이 모두 다른 압축 출력 꼴**(LF · 빈 줄 없음 · 파싱 불가 줄 먼저 · 항목 created_at 순)이면 바이트 동일(`n7_clean_feed_roundtrip_is_byte_identical`).
  created_at 이 같은 항목이 둘 이상이면 그 사이 차례는 HashMap 순회 차례라 재기동마다 바뀔 수 있다(`state.rs` by_id HashMap → into_values → created_at 만으로 정렬) —
  **기준 de50011f7 에도 같음**(`state.rs:6989`·`:7010`·`:7012-7013` · git blame = 22b8f5404 첫 커밋) · 둘째 정렬 키는 이 판에 넣지 않음(state.rs 재수정 · codex 2R C).
  그 밖 꼴은 종전 `str::lines()` 압축과 같은 뜻으로 정규화 — CRLF → LF · 빈 줄 버림 · 항목 재직렬화 · BOM 으로 시작하는 줄은 파싱 불가 줄로 원문 보존 ·
  1MiB 긴 줄 그대로(`n7_noncanonical_clean_feed_normalizes_like_lines` · 줄 쪼개기를 `str::lines()` 로 바꾼 변이에서도 같은 결과 = 종전과 같은 뜻 실측).
- (codex 1R ④ 반영) 끝 판독(`metadata`·`seek`·`read`) 실패 = 「줄바꿈 필요」 쪽 + stderr 1줄(빈 줄 하나는 복원이 버림 · 반대쪽 비용 = 다음 항목 소실) ·
  기동 압축의 임시 파일 생성·쓰기·rename 실패 = stderr 1줄(원본 그대로 = 종전).

## 반례 3
- R1 `{..."status":"pend`(줄바꿈 없음) + 다음 append → 종전: 두 줄이 한 줄로 붙어 다음 항목 소실 · 이후: 앞에 `\n` → 다음 항목 복원, 조각은 unparsed 보존.
- R2 끝이 `한`(3바이트)의 첫 바이트에서 끊김 + 다음 append → 종전: 전체 0건 · 이후: 앞 항목들 + 다음 항목 복원, 조각 바이트 보존.
- R3 데몬이 끊김 직후 죽고 재시작만(append 없음) → 종전: ASCII 면 치유 · 글자 중간이면 영구 0건 · 이후: 둘 다 복원·조각 보존(+ 압축이 끝 줄바꿈을 붙여 치유).

## 부작용
- append 마다 마지막 1바이트 읽기 1회(사람 속도 볼륨) · 파싱 불가 줄의 깨진 바이트는 U+FFFD 로 바뀐다(그 줄은 원래 해석 불가 조각 · 나머지 글자는 보존).
- 파싱 가능한 줄 안에 깨진 바이트가 있으면(문자열 값 속) 그 항목이 U+FFFD 를 담고 복원된다(종전 = 피드 전체 소실).

## 되돌리기 1줄
- 이 커밋 revert(복원 블록 판독부 + persist_feed_item · 파일 형식 무변 — 새 판이 쓴 파일을 옛 판이 그대로 읽는다).
