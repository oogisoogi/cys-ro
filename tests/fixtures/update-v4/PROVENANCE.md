# update-v4 견본 출처 (TICKET=cysr-1121-v4 · 2026-11-27 · 673)

실측 = 맥 VM `skip1116-m19b` 의 사본(w10-v4-m19b · 원본 무변경 · 실측 뒤 `tart delete`) · macOS 26.6.2 · CLT 없음 · 계정 admin. 파일 = doctor 표준 출력 바이트 그대로.

| 파일 | 명령(VM 안) | 바이너리 판 | rc | 요점 |
|---|---|---|---|---|
| doctor-bundle.json | `/Applications/cysr.app/Contents/MacOS/cys doctor --json` | 1.1.19(번들) | 0 | FAIL 0 · app-seal·runtime-seal OK |
| doctor-bundle-tampered.json | 위와 같음 — 그 전에 `runtime/python/lib/python3.12/this.py` 끝에 1줄 덧붙임 | 1.1.19(번들) | 1 | FAIL = app-seal·runtime-seal |
| doctor-runner-tampered.json | `~/.cys/update/runner/cys doctor --json`(같은 변조 상태) | **1.1.20**(그 VM 의 러너 사본 · pack-version WARN 「팩 1.1.19 ≠ 바이너리 1.1.20」) | 0 | FAIL 0 · app-seal·runtime-seal SKIP(번들 밖) |

같은 판(1.1.19) 번들 대 러너 사본의 SKIP/OK 비대칭은 우리 맥에서 따로 실측(개인 경로가 있어 견본에 넣지 않음 · 워커 폴더 `p0/d_*.json`).

sha256:
ae3416f31b302dc008128d2c125dc396bc9ec8aa3b77a5fd0ec4bf90192693ac  doctor-bundle-tampered.json
a32e1990ac549b2d22c309c640642f922034ef4a109c4f1fea3f46b0ce4deb96  doctor-bundle.json
4b54472d48191f587858d108582c9b12de5f87c970bd7ccf324a90873f4d08b6  doctor-runner-tampered.json
