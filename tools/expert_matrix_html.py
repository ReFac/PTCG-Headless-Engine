"""Build a standalone training matchup report from the two saved matrices."""

import argparse
import json
from pathlib import Path

DEFAULT = Path(__file__).resolve().parents[1] / "reports/training/experts"


def compact(path):
    data = json.loads(path.read_bytes())
    groups = []
    for group in data["groups"]:
        slots = [
            [key, c["name"], c["support"], c["core"], c["tech_candidate"]]
            for key, c in group["slots"].items()
        ]
        groups.append([group["label"], len(group["members"]), slots])
    scores = {}
    for row in data["matchups"]:
        a, b = row["groups"]
        w, d, loss = (row[k] for k in ("wins", "draws", "losses"))
        scores[f"{a},{b}"] = [w, d, loss]
        scores[f"{b},{a}"] = [loss, d, w]
    if len(scores) != len(groups) * (len(groups) - 1):
        raise ValueError(f"Incomplete pairings in {path}")
    return dict(
        groups=groups,
        scores=scores,
        matrix=data["matrix"],
        decks=data["training_decks"],
        games=data["valid_games"],
        excluded=data["invalid_pairs"],
        pairs=data["pairs_per_matchup"],
        prior=data["prior_games"],
        sims=data["sims"],
    )


PAGE = r"""<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none';style-src 'unsafe-inline';script-src 'unsafe-inline'">
<title>构筑对阵与卡位 · PTCG</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#f5f6f3;color:#172b34;font:15px/1.55 system-ui,sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1250px;margin:auto;padding:36px 25px}
h1,h2,p{margin:0}h1{font-size:clamp(25px,4vw,36px);letter-spacing:-1px}h2{font-size:19px}
small,p{color:#53686e;font-size:14px}small{display:block}
b{color:#006657}button,select{border:1px solid #cbd6d6;background:white;color:inherit;cursor:pointer;font:inherit;padding:7px 13px;border-radius:7px}
button:hover,select:hover{border-color:#143e43}button:focus-visible,select:focus-visible{outline:3px solid #2c6bc6;outline-offset:2px}
button[aria-pressed=true]{background:#17464a;color:white;border-color:#17464a}
header,.row,nav{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:10px}
nav{gap:5px;justify-content:flex-start}
header b{font-size:12px;letter-spacing:2px}
.dashboard{display:grid;grid-template-columns:minmax(0,1fr) 320px;gap:16px;margin:24px 0 16px}
article,aside{padding:21px;background:white;border:1px solid #dfe6e3;border-radius:14px;min-width:0}
.key{font-size:13px;color:#475b61}.key i{display:inline-block;height:10px;width:110px;background:linear-gradient(90deg,#be5328,#f5f5f0,#007562);border-radius:4px;margin:0 6px}
.scroll{overflow:auto;padding:5px 0}
table{width:100%;border-collapse:separate;border-spacing:4px;table-layout:fixed;min-width:670px;font-size:13px}
td,th{padding:0;text-align:center}th:first-child{width:34%;text-align:left}
table button{display:block;width:100%;padding:5px;border:1px solid transparent;border-radius:5px;font-size:inherit}
th button{display:flex;text-align:left;align-items:center;gap:6px;justify-content:space-between;line-height:1.3;font-weight:600}
th span{font-weight:400;white-space:nowrap;color:#53686e}
td button{height:45px;font-weight:650;padding:0}td button.active{outline:2px solid #192f39;outline-offset:1px}
th button.active{background:#e4f1eb;color:#065b51}
aside{display:flex;flex-direction:column;gap:14px}
#detail{display:grid;gap:12px}#detail strong{font-size:42px;line-height:1.2}#detail div{background:#f4f7f5;border-radius:9px;padding:12px}
#detail .score{display:flex;justify-content:space-around;text-align:center}
.score em{font-style:normal;font-weight:650;font-size:21px}
#slots{max-height:410px;overflow:auto;display:grid;grid-template-columns:repeat(auto-fill,minmax(242px,1fr));gap:10px;margin-top:15px}
.slot{border:1px solid #e1e6e5;border-radius:8px;padding:10px 12px}
.slot small{font-size:12px;overflow-wrap:anywhere}
#filters{margin-top:16px}select{max-width:100%}
footer{margin:20px 0 10px}footer p{margin-top:7px}
@media(max-width:995px){.dashboard{grid-template-columns:1fr}#detail{grid-template-columns:repeat(2,1fr)}}
@media(max-width:620px){main{padding:20px 12px}article,aside{padding:14px}#detail{grid-template-columns:1fr}th:first-child{position:sticky;left:0;background:white;width:175px}table{min-width:625px}}
</style>
<main>
<header><div><b>PTCG　/　训练集分析</b><h1>构筑对阵与卡位</h1><p id="totals"></p></div>
<nav aria-label="选择地区"><button id="zh-CN">简中</button><button id="en">英文</button></nav></header>
<section class="dashboard">
<article>
<div class="row"><h2>行方对列方的得分率</h2><span class="key">劣势 <i></i> 优势</span></div>
<p>列号对应左侧分组。选择色块查看交手记录，选择组名查看卡位。</p>
<div class="scroll"><table id="grid" aria-label="对阵得分矩阵"></table></div>
<small>每组名称取自聚类中心的代表卡，未使用赛事牌型标签。两张代表卡未必出现在同一副牌里。</small>
</article>
<aside><div class="row"><h2>交手记录</h2><button id="swap">互换视角 ⇄</button></div>
<section id="detail" aria-live="polite"></section></aside>
</section>
<article id="cards">
<div class="row"><h2>组内卡位</h2><select id="group" aria-label="选择分组"></select></div>
<nav id="filters" aria-label="筛选卡位"></nav>
<p id="hint"></p><div id="slots"></div>
</article>
<footer><b>如何解读</b><p id="method"></p>
<p>对角线固定为 50%，未模拟组内对阵。矩阵用于专家训练，无法据此推断真实赛事胜率或新模型的提升幅度。</p>
<p>卡位按第几张副本单独统计。相同规则的异画合并，同名不同效果的卡分开计算。所有卡位建议均为频率推断，不能直接拼成一副 60 张套牌。</p>
</footer></main>
<script id="data" type="application/json">__DATA__</script>
<script>
"use strict";
const el=id=>document.getElementById(id), data=JSON.parse(el("data").textContent);
const pct=p=>(100*p).toFixed(1)+"%";
const esc=x=>String(x).replaceAll("&","&amp;").replaceAll("<","&lt;").replaceAll(">","&gt;").replaceAll('"',"&quot;");
let d, a, b, selected, mode=0;
const label=i=>esc(d.groups[i][0]);
function color(p){
 const t=Math.min(1,Math.abs(p-.5)*2.5), end=p>=.5?[0,107,91]:[174,66,22];
 const rgb=end.map((x,i)=>Math.round(x*t+(1-t)*[244,246,242][i]));
 const [r,g,b]=rgb.map(v=>v<=10?v/3294.6:((v/255+.055)/1.055)**2.4);
 return "background:rgb("+rgb+");color:"+(r*.2126+g*.7152+b*.0722<.179?"white":"#000");
}
function show(i,j){
 a=i;b=j;
 el("grid").querySelectorAll("[data-cell]").forEach(x=>x.classList.toggle("active",x.dataset.cell===a+","+b));
 const row=d.scores[[a,b]], p=d.matrix[a][b];
 el("swap").disabled=a===b;
 let html='<div><small>行方</small>'+label(a)+'<small>对阵</small>'+label(b)+'</div>';
 if(row){
  const [w,t,l]=row, n=w+t+l;
  html+='<div><small>收缩后得分率</small><strong>'+pct(p)+'</strong><small>原始得分率 '+pct((w+t/2)/n)+' · '+n+' 局</small></div>';
  html+='<div class="score">'+row.map((v,i)=>'<span><em>'+v+'</em><small>'+"胜平负"[i]+'</small></span>').join("")+'</div>';
  html+='<small>平局计半分。加入 '+d.prior+' 局得分率 50% 的先验，减轻小样本波动。</small>';
 }else html+='<p>同组按 50% 处理，无原始对局。</p>';
 el("detail").innerHTML=html;
 selectGroup(a);
}
function selectGroup(index){
 selected=index; el("group").value=String(index);
 el("grid").querySelectorAll("[data-group]").forEach(x=>x.classList.toggle("active",x.dataset.group===String(index)));
 const [,size,items]=d.groups[index], lists=[[],[],[]];
 for(const [id,name,support,core,tech] of items){
  support.forEach((n,k)=>lists[k<core?0:tech?2:1].push({id,name,k,n}));
 }
 const tabs=["核心副本","可调副本","低频候选"];
 el("filters").innerHTML=tabs.map((t,i)=>'<button aria-pressed="'+(mode===i)+'" data-tab="'+i+'">'+t+' · '+lists[i].length+'</button>').join("");
 el("hint").textContent=["至少 80% 的组内牌表携带该副本。","其余可调整的副本，按组内出现频率排列。","不超过 20% 的牌表携带，最多一张，排除基本能量。仅提示可能的针对卡。"][mode];
 const list=lists[mode].sort((x,y)=>y.n-x.n||x.id.localeCompare(y.id)||x.k-y.k);
 el("slots").innerHTML=list.map(({id,name,k,n})=>'<div class="slot"><b>'+esc(name)+'</b><small>'+esc(id)+'</small>第 '+(k+1)+' 张 · '+n+'/'+size+' 副 · '+pct(n/size)+'</div>').join("")||"<p>本组没有符合条件的副本。</p>";
 el("slots").scrollTop=0;
}
function change(region){
 d=data[region]; mode=0;
 for(const key in data)el(key).setAttribute("aria-pressed",String(key===region));
 el("totals").textContent=d.decks+" 副训练牌表　·　"+d.games.toLocaleString("zh-CN")+" 局有效对战　·　排除 "+d.excluded+" 对";
 el("method").textContent="各牌表归入权重最高的分组。每两个不同分组抽取 "+d.pairs+" 对牌表，每对用同一种子交换席位。双方均由冻结的分区模型 League 控制，搜索预算为 "+d.sims+"。";
 el("group").innerHTML=d.groups.map((g,i)=>'<option value="'+i+'">'+label(i)+'（'+g[1]+' 副）</option>').join("");
 el("grid").innerHTML='<thead><tr><th>分组与牌表数</th>'+d.groups.map((g,i)=>'<th title="'+label(i)+'">'+(i+1)+'</th>').join("")+'</tr></thead><tbody>'+d.matrix.map((row,i)=>
  '<tr><th scope="row"><button data-group="'+i+'">'+label(i)+'<span>'+d.groups[i][1]+' 副</span></button></th>'+
  row.map((p,j)=>'<td><button title="'+label(i)+' 对 '+label(j)+'" aria-label="第 '+(i+1)+' 组对第 '+(j+1)+' 组 '+pct(p)+'" data-cell="'+i+','+j+'" style="'+color(p)+'">'+pct(p)+'</button></td>').join("")+'</tr>').join("")+'</tbody>';
 show(0,1);
}
el("grid").onclick=e=>{
 const x=e.target.closest("button");if(!x)return;
 if(x.dataset.cell)show(...x.dataset.cell.split(",").map(Number));
 else {mode=0;selectGroup(Number(x.dataset.group));el("cards").scrollIntoView({block:"nearest"});}
};
el("swap").onclick=()=>show(b,a);
el("group").onchange=e=>selectGroup(Number(e.target.value));
el("filters").onclick=e=>{if(e.target.dataset.tab){mode=Number(e.target.dataset.tab);selectGroup(selected);}};
for(const key in data)el(key).onclick=()=>change(key);
change("zh-CN");
</script></html>
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=DEFAULT)
    parser.add_argument(
        "--check", action="store_true", help="verify saved report without writing"
    )
    args = parser.parse_args()
    data = {k: compact(args.directory / f"matrix-{k}.json") for k in ("zh-CN", "en")}
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False)
    page = PAGE.replace("__DATA__", text.replace("<", r"\u003c")).encode()
    dest = args.directory / "matchups.html"
    if args.check:
        if dest.read_bytes() != page:
            parser.error("stale HTML report")
    else:
        dest.write_bytes(page)


if __name__ == "__main__":
    main()
