import assert from "node:assert/strict";
import {test} from "node:test";
import {readFileSync} from "node:fs";
import pg from "pg";
import {adminHistory} from "./history.mjs";

test("GM history requires an administrator before any database access",async()=>{
    const history=adminHistory({query(){assert.fail("unexpected query")}},1);
    for(const user of [null,{admin:false},{admin:"true"}]){
        await assert.rejects(history.read(user,new URLSearchParams("gm=1")),{status:403});
    }
});

const url=process.env.SILKROAD_HISTORY_TEST_DATABASE;
test("GM filter, flags, paging, shard isolation and website permissions",{skip:!url},async()=>{
    assert.equal(new URL(url).hostname,"127.0.0.1");
    assert.match(new URL(url).pathname,/^\/qa_gm_[0-9]+$/);
    const db=new pg.Client({connectionString:url});
    await db.connect();
    const history=adminHistory(db,1), admin={admin:true,id:1,username:"Example"};
    const read=q=>history.read(admin,new URLSearchParams(q));
    try{
        await db.query("BEGIN");
        const sql=readFileSync(new URL("./history.sql",import.meta.url),"utf8");
        await db.query(sql);
        await db.query(sql);
        await db.query(`INSERT INTO road_admin_action(shard,actor,operator_name,kind,subject,gm_review)
            SELECT 1,1,'Example · GM','GM · Make item · Queued','100 × test item',n=1 FROM generate_series(1,51) n;
            INSERT INTO road_admin_action(shard,actor,operator_name,kind,subject,gm_review)
            VALUES(2,1,'Another server','GM · Ping · OK','Other',true);
            SET LOCAL ROLE rusty_website`);
        await history.record(admin,"Forum reply","Topic #1");
        const first=await read("gm=1"),second=await read("gm=1&page=2");
        assert.ok(first.more && !second.more);
        assert.equal(first.entries.length,50);
        const all=first.entries.concat(second.entries);
        assert.equal(new Set(all.map(r=>r.ref)).size,51);
        assert.ok(all.every(r=>r.in_game && r.shard===1 && r.operator_name==="Example · GM"));
        assert.equal((await read("large=1")).entries.length,1);
        assert.equal((await read("gm=1&large=1")).entries[0].subject,"100 × test item");
        assert.ok((await read("")).entries.some(r=>r.kind==="Forum reply" && !r.in_game));
        const {rows}=await db.query("SELECT has_column_privilege(current_user,'road_admin_action','gm_review','INSERT') AS allowed");
        assert.equal(rows[0].allowed,false);
    }finally{
        await db.query("ROLLBACK");
        await db.end();
    }
});
