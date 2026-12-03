# update-v4 견본 출처 (TICKET=cysr-1121-v4 · 2026-11-27 · 673)

실측 = 맥 VM `skip1116-m19b` 의 사본(w10-v4-m19b · 원본 무변경 · 실측 뒤 `tart delete`) · macOS 26.6.2 · CLT 없음 · 계정 = VM 기본 계정(이름 가림). 파일 = doctor 표준 출력 바이트 그대로(아래 「가림」 2곳만 예외).

| 파일 | 명령(VM 안) | 바이너리 판 | rc | 요점 |
|---|---|---|---|---|
| doctor-bundle.json | `/Applications/cysr.app/Contents/MacOS/cys doctor --json` | 1.1.19(번들) | 0 | FAIL 0 · app-seal·runtime-seal OK |
| doctor-bundle-tampered.json | 위와 같음 — 그 전에 `runtime/python/lib/python3.12/this.py` 끝에 1줄 덧붙임 | 1.1.19(번들) | 1 | FAIL = app-seal·runtime-seal |
| doctor-runner-tampered.json | `~/.cys/update/runner/cys doctor --json`(같은 변조 상태) | **1.1.20**(그 VM 의 러너 사본 · pack-version WARN 「팩 1.1.19 ≠ 바이너리 1.1.20」) | 0 | FAIL 0 · app-seal·runtime-seal SKIP(번들 밖) |

같은 판(1.1.19) 번들 대 러너 사본의 SKIP/OK 비대칭은 우리 맥에서 따로 실측(개인 경로가 있어 견본에 넣지 않음 · 워커 폴더 `p0/d_*.json`).

가림(TICKET=cysr-1122-v4 · 2026-12-04 · 1.1.22 이식 때): 파일마다 `detail` 2곳의 VM 홈 경로(맥 홈 폴더 꼴 · 계정 이름 포함)를 `~/` 로 바꿨다(개인·계정 경로 0 게이트 ·
저장소 관례 = 실홈 경로 금지). 바뀐 항목은 둘 다 FAIL 이 아닌 각성 hook 항목이라 V4 판독(이름·상태 · detail 은 FAIL 항목만 기록)과 시험 단언에 닿지 않는다.
그 밖 바이트는 실측 그대로다.

sha256(가린 뒤 · 지금 파일):
b968c0ef5127904d0f0360ccd3c91023ccc82a0ec6f70db0d6bb6944b41e2c38  doctor-bundle-tampered.json
9cb3907f9dcb9f75d68fa34b91288f2acb900dd32f8aa3769f140f0a1369867e  doctor-bundle.json
cc1a05524025da11533eeb9cbae8921deb2f30a76d06e23256d966d013949070  doctor-runner-tampered.json

sha256(실측 원본 · 가리기 전 · c217ec947):
ae3416f31b302dc008128d2c125dc396bc9ec8aa3b77a5fd0ec4bf90192693ac  doctor-bundle-tampered.json
a32e1990ac549b2d22c309c640642f922034ef4a109c4f1fea3f46b0ce4deb96  doctor-bundle.json
4b54472d48191f587858d108582c9b12de5f87c970bd7ccf324a90873f4d08b6  doctor-runner-tampered.json
