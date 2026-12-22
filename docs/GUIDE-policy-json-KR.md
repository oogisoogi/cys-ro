# `~/.cys/policy.json` — 좌석 정책 키 (1.1.8)

파일이 없거나 키가 없으면 아래 「기본값」으로 동작한다. 고친 뒤에는 **좌석을 재기동해야** 기동 인자에 반영된다.

| 키 | 뜻 | 기본값 | 근거 |
|---|---|---|---|
| `deny_self_approve` | 승인 요청을 낸 좌석·pane 밖 미귀속 프로세스의 `allow` 를 막는다 | `true` | §3.2 자기승인 차단 |
| `rc_allowed_roles` | Remote Control(폰 노출)을 켜도 되는 좌석 역할명 목록. 목록 **밖** 역할(과 부서 데몬 좌석 전부)은 기동 인자 `--settings` 로 `remoteControlAtStartup:false` + `disableRemoteControl:true` 가 붙고, 기동 뒤 대화 기록에서 RC 켜짐이 보이면 데몬이 끈다 | `["master"]` | BACKLOG D25 · master 결정 [master#99924a73] |
| `rc_master_autostart` | 본부 master 좌석이 시작할 때 Remote Control 을 **켠다**(기동 인자 `--settings` 에 `remoteControlAtStartup:true` · 사용자 설정의 false 보다 위). `false` 일 때만 끈다 — 끔 = 켜는 값을 싣지 않는 것뿐(강제 끄기 아님 · 그때는 사용자 설정 `remoteControlAtStartup` 을 따른다 = 종전). cso·worker·부서 데몬 좌석은 이 키와 무관하게 꺼짐 강제 · `rc_allowed_roles` 에서 `master` 를 빼면 master 도 꺼짐 | `true` | 박사님 11-23 「rc는 기본이다 … 단, 마스터만이다」 · TICKET=cysr-1118-seat ④ |
| `seat_cross_session_refuse` | master·부서장·CEO 가 아닌 Claude 좌석(워커·CSO·리뷰어 등)이 같은 계정의 **다른 Claude 세션이 보내는 메시지를 받지 않게** 한다(기동 인자 `--settings` 에 `crossSessionInbound:"refuse"`). `false` 일 때만 끈다 — 끔 = 이 값을 싣지 않는 것뿐이라 그때는 Claude Code 가 제 순서대로 정한다(관리자가 깐 managed 설정 → 사용자 설정 · 폴더 설정은 더 엄격할 때만). 켜 두어도 managed 설정에 `accept` 가 있으면 그것이 이긴다 | `true` | Claude Code 문서 「Control inbound messages」 |
| `seat_permissions_allow` | claude 좌석 기동 인자 `--settings` 의 `permissions.allow` 로 싣는 목록(분류기 오탐 완화 장치) | 없음(빈 목록) | BACKLOG D24ⓒ · 효과 미검증 → 기본 0 |

- **워커에서 RC 를 켜려면** `rc_allowed_roles` 에 그 좌석의 역할명(`cysr list` 의 `role=`)을 넣고 좌석을 재기동한다. 역할명은 `worker-N` 처럼 번호가 붙을 수 있다 — 재기동 뒤 번호가 바뀌면 목록도 고쳐야 한다.
- 사용자 `~/.claude.json`·`~/.claude/settings.json` 의 `remoteControlAtStartup` 값은 cysr 이 고치지 않는다(좌석 기동 인자가 그 값보다 이긴다 — `disableRemoteControl` 은 어느 출처든 true 면 이기는 병합 규칙).
- **다른 세션의 메시지 거부(1.1.24)**: 좌석은 권한 확인을 건너뛰는 모드로 뜨는데, 보내는 세션도 그 모드면 Claude Code 는 묻지 않고 전달한다 — 남의 글이 지시처럼 읽히지 않게 워커 쪽에서 받지 않는다(보낸 쪽 Claude 에는 거부됐다는 알림이 간다). `cysr send`·창에 직접 친 말·그 좌석 안의 하위 에이전트와 주고받는 말은 다른 길이라 그대로다. Claude Code 2.1.224(윈도우 2.1.234)부터 듣고, 그보다 옛 판은 이 값을 모르고 지나친다. 이미 떠 있는 좌석은 다시 띄워야 적용된다 — 떠 있는 채로 역할을 바꾼 좌석(`cysr claim-role`)도 띄울 때의 설정 그대로다. `cysr new-surface --cmd` 로 바로 띄운 좌석에는 걸리지 않는다(그 자리에서 알린다). `rc_allowed_roles` 에 넣은 워커에도 걸리므로, 다른 기기의 Claude 세션이 그 워커에게 말을 보내야 하면 이 값을 끈다.
- agents.json 의 claude `cmd` 에 이미 `--settings` 를 넣어 두었으면 cysr 은 둘째 `--settings` 를 붙이지 않는다(그때는 기동 뒤 감시만 동작 · 다른 세션의 메시지를 막으려면 그 설정 파일에 `"crossSessionInbound": "refuse"` 를 직접 적는다).
- 좌석 기동 설정 파일 = `~/.cys/seat-settings/<역할>-<내용 해시 8자>.json`(기동 때마다 다시 쓴다 · 내용이 다르면 파일도 달라 본부·부서 데몬이 서로 덮지 않는다). 그 폴더에 쓸 수 없으면 데몬 상태 폴더의 `seat-settings/` 에 쓰고, 거기도 안 되면 설정 없이 띄운 뒤 무엇이 안 걸렸는지 알린다.
