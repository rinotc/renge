const form = document.querySelector("#event-editor");
const catalog = JSON.parse(form.dataset.catalog);
const templates = JSON.parse(form.dataset.templates || "[]");
const defaults = JSON.parse(form.dataset.defaults || "[]");
const list = document.querySelector("#properties");
const add = document.querySelector("#add-field");
const preset = document.querySelector("#preset");
const removeTemplate = document.querySelector("#delete-template");
const managing = Boolean(removeTemplate);
const types = {user:"ユーザー選択", text:"文字列（一行）", multiline_text:"文字列（複数行）",
  date:"日付", time:"時間", single:"単一選択", multi:"複数選択"};
let fields = JSON.parse(form.dataset.initial || "[]");
let selected, dirty = false;

function node(tag, text, className) {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (className) el.className = className;
  return el;
}
function group(select, label, items) {
  const el = node("optgroup");
  el.label = label;
  for (const [value, name] of items) el.append(new Option(name, value));
  if (items.length) select.append(el);
}
function problem(message) {
  const error = document.querySelector("#field-error");
  error.textContent = message;
  error.hidden = !message;
  if (message) error.scrollIntoView({block:"nearest"});
}
function valueControl(f) {
  const value = f.values[0] || "";
  if (f.kind === "multi") {
    const choices = node("div");
    for (const option of f.options) {
      const label = node("label", null, "choice");
      const box = node("input");
      box.type = "checkbox";
      box.checked = f.values.includes(option);
      box.onchange = () => {
        f.values = box.checked ? [...f.values,option] : f.values.filter(v => v !== option);
      };
      label.append(box, option);
      choices.append(label);
    }
    return choices;
  }
  let input;
  if (["single","user"].includes(f.kind)) {
    input = node("select");
    input.append(new Option("未選択",""));
    if (f.kind === "user") {
      for (const m of document.querySelector("#members").options) {
        if (f.key !== "owner" || m.dataset.role !== "viewer") input.append(m.cloneNode(true));
      }
      if (value && !Array.from(input.options).some(o => o.value === value)) {
        input.append(new Option("所属なし（選び直してください）",value));
        input.setCustomValidity("有効な所属者を選び直すか、未選択にしてください。");
      }
    } else for (const option of f.options) input.append(new Option(option, option));
  } else if (f.kind === "multiline_text") {
    input = node("textarea");
    input.maxLength = 10000;
  } else {
    input = node("input");
    input.type = f.kind;
    if (f.kind === "text") input.maxLength = 255;
  }
  input.value = value;
  input.setAttribute("aria-label", f.label || types[f.kind]);
  input.oninput = () => { input.setCustomValidity(""); f.values = input.value.trim() ? [input.value] : []; };
  return input;
}

function render(editing = null) {
  problem("");
  list.replaceChildren();
  add.replaceChildren(new Option("＋ 項目の種類を選択",""));
  group(add,"自由項目",Object.entries(types));
  group(add,"連携項目",catalog.filter(c => !fields.some(f => f.key === c.key)).map(c => [c.key,c.label]));
  add.disabled = fields.length >= 64;
  fields.forEach((f,i) => {
    const row = node("div",null,"property");
    const key = node("div");
    const body = node("div");
    const tools = node("div",null,"tools");
    const linked = catalog.find(c => c.key === f.key);
    const choice = ["multi","single"].includes(f.kind);
    const edit = editing === f || managing || !f.label.trim() || (choice && !f.options.length);
    if (edit) {
      const label = node("input");
      label.placeholder = "項目名";
      label.setAttribute("aria-label","項目名");
      label.value = f.label;
      label.required = true;
      label.maxLength = 80;
      label.oninput = () => { f.label = label.value.trim(); };
      key.append(label);
      if (editing === f) requestAnimationFrame(() => label.focus());
    } else key.append(node("strong",f.label));
    key.append(node("div",linked ? "連携 · " + linked.label : types[f.kind],"muted"));
    if (edit && choice && !linked) {
      const label = node("label","選択肢（1行に1件）");
      const options = node("textarea");
      options.value = f.options.join("\n");
      options.required = true;
      options.oninput = () => {
        f.options = options.value.split("\n").map(v=>v.trim()).filter(Boolean);
      };
      label.append(options);
      body.append(label);
    } else if (!managing && (!edit || !choice || linked)) body.append(valueControl(f));
    else if (choice) body.append(node("small", f.options.join(" ／ ")));
    function action(name, callback, disabled=false) {
      const btn = node("button",name);
      btn.type = "button";
      btn.disabled = disabled;
      btn.onclick = callback;
      tools.append(btn);
    }
    if (!managing) action(edit ? "項目を確定" : "項目を編集", () => {
      if (edit && (!f.label || (choice && !f.options.length))) return problem("項目名と選択肢を入力してください。");
      if (edit && choice) f.values = f.values.filter(v=>f.options.includes(v));
      render(edit ? null : f);
    });
    function move(to) {
      fields.splice(to,0,fields.splice(i,1)[0]);
      dirty = true;
      render();
    }
    action("↑ 上へ",()=>move(i-1),i===0);
    action("↓ 下へ",()=>move(i+1),i===fields.length-1);
    action("削除",()=>{
      if (f.values.length && !confirm(f.label+" の値も削除しますか？")) return;
      fields.splice(i,1);
      dirty = true;
      render();
    });
    body.append(tools);
    row.append(key,body);
    list.append(row);
  });
}

add.onchange = () => {
  if (!add.value) return;
  const linked = catalog.find(c=>c.key===add.value);
  const f = linked ? structuredClone(linked) : {label:"",kind:add.value,options:[],values:[]};
  fields.push(f);
  dirty = true;
  render(linked ? null : f);
};
function loadPreset() {
  if (dirty && !confirm("現在の項目を置き換えますか？")) {
    preset.value = selected;
    return;
  }
  selected = preset.value;
  const own = templates.find(t=>t.id===selected);
  fields = structuredClone((own || defaults.find(t=>t.id===selected)).fields);
  if (managing) {
    form.elements.id.disabled = !own;
    form.elements.id.value = own?.id || "";
    form.elements.name.value = own?.name || "";
    removeTemplate.hidden = !own;
  }
  dirty = false;
  render();
}
if (preset) {
  group(preset,"標準",defaults.map(t=>[t.id,t.name]));
  group(preset,"団体",templates.map(t=>[t.id,t.name]));
  preset.onchange = loadPreset;
  loadPreset();
} else render();
form.addEventListener("input",e=>{if (e.target!==preset) dirty=true;});
form.addEventListener("candidate",({detail})=>{
  fields = structuredClone(defaults.find(t=>t.id==="basic").fields);
  preset.value = selected = "basic";
  fields.find(f=>f.key==="day").values = [detail.iso];
  fields.push({...catalog.find(c=>c.key==="status"),values:["仮"]});
  dirty = true;
  render();
});
form.onsubmit = event => {
  const fail = message => {event.preventDefault();problem(message);};
  if (event.submitter===removeTemplate) {
    if (!confirm("このテンプレートを削除しますか？")) event.preventDefault();
    return;
  }
  const name = managing ? form.elements.name : form.elements.title;
  if (!name.value.trim()) return fail("名前を入力してください。");
  if (!managing && new TextEncoder().encode(name.value).length>100) return fail("行事名は100バイト以内で入力してください。");
  if (managing && templates.some(t=>t.id!==selected && t.name===name.value.trim())) return fail("同名のテンプレートがあります。");
  const labels = new Set(["行事名","種別","年度"]);
  for (const f of fields) {
    if (!f.label || labels.has(f.label)) return fail("項目名を重複しないように入力してください。");
    labels.add(f.label);
    if (["single","multi"].includes(f.kind)) {
      if (!f.options.length || f.options.length>64 || f.options.some(o=>o.length>100) || new Set(f.options).size!==f.options.length)
        return fail(f.label+" の選択肢は各100文字以内、重複なしで1〜64件入力してください。");
      f.values = f.values.filter(v=>f.options.includes(v));
    }
  }
  const get = key=>fields.find(f=>f.key===key)?.values[0];
  const day=get("day"), month=get("month"), status=get("status");
  if (day && get("end_day")<day) return fail("終了日は開催日以降にしてください。");
  if ((month && day) || (status==="月のみ" && !month) || (status==="未定" && (month || day)) ||
      (["仮","確定"].includes(status) && !day))
    return fail("確定・仮は開催日、月のみは開催月を指定し、未定はどちらも空欄にしてください。");
  form.elements.fields.value = JSON.stringify(fields);
};
document.querySelector("#save-fields").disabled = false;
