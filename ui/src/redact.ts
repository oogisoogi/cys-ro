// redact.ts — 화면에 보일 명령 원문에서 비밀값처럼 보이는 곳을 「[가림]」으로 바꾸는 순수 함수 (TICKET=cysr-1122-ui-board-1202 E#3)
//
// ★정본 = 데몬 channels.rs `redact`(바깥 채널 발송 전 가림 · 같은 꼴의 토큰 패턴). 두 규칙이 갈라지지 않게 표본 한 묶음
//   `src/bin/cysd/testdata/redact_samples.json` 을 Rust 시험과 이 파일 시험(redact.test.ts)이 같이 읽는다.
// ★다른 점 하나(일부러): 홈 경로는 **사용자 이름 칸만** 가린다(`/Users/[가림]/proj/build`). 데몬은 경로 통째를 지우지만
//   화면의 승인 띠는 사람이 「무엇을 어디에 하려는지」 보고 허락을 정하는 자리라 경로 꼴이 남아야 한다(master#40942bcc).
// ★가림은 자르기보다 먼저 한다 — 자른 뒤 가리면 잘린 토큰 앞머리가 길이 하한에 못 미쳐 패턴을 빠져나간다(redactThenClip).

export const REDACT_MARK = "[가림]";

/** 토큰 꼴(channels.rs redact 와 같은 순서·같은 길이 하한) — 맞은 자리 통째를 가린다. */
const TOKEN_PATS: readonly RegExp[] = [
  /xox[baprs]-[A-Za-z0-9-]{8,}/g, // Slack
  /sk-[A-Za-z0-9_-]{16,}/g, // OpenAI
  /gh[pousr]_[A-Za-z0-9]{20,}/g, // GitHub
  /github_pat_[A-Za-z0-9_]{20,}/g,
  /AIza[A-Za-z0-9_-]{20,}/g, // Google
  /AKIA[0-9A-Z]{16}/g, // AWS access key id
  /bearer\s+[A-Za-z0-9._-]{16,}/gi,
  /eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}/g, // JWT
];
/** 홈 경로 — 사용자 이름 칸만(앞머리는 남김). */
const HOME_PATS: readonly RegExp[] = [/(\/Users\/)[^/\s]+/g, /(\/home\/)[^/\s]+/g, /([Cc]:\\Users\\)[^\\\s]+/g];
/** 긴 불투명 문자열(channels.rs 와 같은 하한) — 홈 경로 뒤에 둔다(데몬과 같은 순서). */
const OPAQUE_PATS: readonly RegExp[] = [/\b[0-9a-fA-F]{32,}\b/g, /\b[A-Za-z0-9_-]{40,}\b/g];

/** 비밀값처럼 보이는 곳을 [가림] 으로 — 그 밖의 글은 그대로(명령 낱말·경로 꼴 보존). */
export function redactForDisplay(s: string): string {
  let out = s;
  for (const re of TOKEN_PATS) out = out.replace(re, REDACT_MARK);
  for (const re of HOME_PATS) out = out.replace(re, `$1${REDACT_MARK}`);
  for (const re of OPAQUE_PATS) out = out.replace(re, REDACT_MARK);
  return out;
}

/** 툴팁 한 줄 — 가린 뒤 공백(줄바꿈 포함)을 한 칸으로 접고 앞 max 글자(코드 포인트)만 · 넘치면 「…」. */
export function redactThenClip(s: string, max = 80): string {
  const flat = redactForDisplay(s).replace(/\s+/g, " ").trim();
  const cs = Array.from(flat);
  return cs.length > max ? `${cs.slice(0, max - 1).join("")}…` : flat;
}
