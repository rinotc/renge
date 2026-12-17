import {test} from "node:test";
import assert from "node:assert/strict";
import {candidates} from "../resources/candidates.mjs";
test("日本語の日付と締切、不正な日付を区別する", () => {
  assert.deepEqual(candidates("2027年4月2日(金) 総会\n2027/4/1 参加申込締切\n2027-02-29 研修会\n未知の行事 2028-02-29"), [
    {title:"総会",iso:"2027-04-02",uncertain:false},
    {title:"未知の行事",iso:"2028-02-29",uncertain:true}
  ]);
});
