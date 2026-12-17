// Two-character features and Laplace smoothing on a small local training set.
const examples = [
  ["支部総会", "夏季合宿", "地区大会", "合同練習", "講習会", "周年祝賀会",
   "ブロック活動", "リーダーズスクール", "演武発表会", "研修会", "昇級試験", "大会開催"],
  ["参加申込締切", "要項公開", "内部締切", "受付期限", "振込期限", "入金確認",
   "支払期限", "提出期限", "会場予約", "資料送付", "申請締切", "参加費納付"]
];
function features(text) {
  const chars = Array.from(text);
  return new Set(chars.slice(1).map((c, i) => chars[i] + c));
}
const counts = examples.map(group => {
  const counts = new Map();
  for (const line of group) {
    for (const word of features(line)) counts.set(word, (counts.get(word) || 0) + 1);
  }
  return counts;
});

export function candidates(text) {
  const output = [];
  for (const line of text.split(/\r?\n/)) {
    const date = line.match(/(?:^|[^\d])((\d{4})[年./-](\d{1,2})[月./-](\d{1,2})日?)(?!\d)/);
    if (!date) continue;
    const [, token, year, month, day] = date;
    const iso = [year, month.padStart(2, "0"), day.padStart(2, "0")].join("-");
    const parsed = new Date(iso);
    if (!Number.isFinite(+parsed) || parsed.toISOString().slice(0, 10) !== iso) continue;
    const title = line.replace(token, "").replace(/[（(][日月火水木金土][）)]/g, "").trim();
    if (!title) continue;
    let score = 0;
    for (const word of features(title)) {
      score += Math.log(((counts[0].get(word) || 0) + 1) / ((counts[1].get(word) || 0) + 1));
    }
    if (score >= 0) output.push({title, iso, uncertain: score === 0});
  }
  return output;
}

if (typeof document !== "undefined") {
  const input = document.querySelector("#source-text");
  const results = document.querySelector("#candidate-list");
  document.querySelector("#extract").addEventListener("click", () => {
    results.replaceChildren();
    const rows = candidates(input.value);
    if (!rows.length) results.textContent = "年・月・日を含む行事が見つかりません。";
    for (const row of rows) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn sub";
      btn.style.height = "auto";
      btn.textContent = (row.uncertain ? "要確認　" : "") + row.iso + "　" + row.title;
      btn.addEventListener("click", () => {
        const form = document.querySelector('form[action="/events"]');
        form.closest("details").open = true;
        form.reset();
        form.elements.title.value = row.title;
        form.elements.day.value = row.iso;
        form.elements.status.value = "仮";
        form.elements.title.focus();
      });
      results.appendChild(btn);
    }
  });
}
