"""Build a self-contained, offline tournament scorecard from the validated report."""

import argparse
import json
from pathlib import Path

PAGE = r"""<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>PTCG · 策略对照</title>
<style>
*{box-sizing:border-box}body{background:#f4f6f5;color:#172f39;font:15px/1.55 system-ui,sans-serif;margin:0;font-variant-numeric:tabular-nums}
main{width:min(1160px,96%);margin:36px auto 60px}h1{font-size:32px;letter-spacing:-.04em;margin:8px 0}h2{margin:4px 0;font-size:19px}
small,p{color:#526771}p{margin:4px 0 14px}header,nav,.top{display:flex;gap:12px;align-items:center;flex-wrap:wrap;justify-content:space-between}
section,article{background:white;border:1px solid #d9e2e2;border-radius:12px;margin-top:16px;padding:20px}
.top{align-items:stretch}.top article{flex:1;min-width:min(100%,285px)}.top b{display:block;font-size:24px;margin:6px 0}
button{font:inherit;cursor:pointer;padding:7px 15px;background:white;color:inherit;border:1px solid #c6d4d6;border-radius:7px}
button[aria-pressed=true]{background:#123848;color:white;border-color:#123848}button:focus-visible{outline:3px solid #de7615}
nav{margin-top:20px}.scroll{overflow-x:auto}table{width:100%;border-collapse:collapse;text-align:right;white-space:nowrap}
th,td{padding:9px 11px;border-bottom:1px solid #edf1f1}th{font-size:13px;color:#526771}tr:last-child td{border:0}
td:first-child,th:first-child{text-align:left;position:sticky;left:0;background:white;z-index:1}
td:first-child{font-weight:600}tbody tr:hover td{background:#f4fafb}code{font-size:13px}
meter{vertical-align:middle;margin-right:9px;width:82px;accent-color:#128071}
#grid td,#grid th{text-align:center;font-size:13px;padding:8px 5px;border:2px solid white}
#grid td:first-child{text-align:left;padding-right:12px}#grid button{font-size:13px;width:100%;padding:5px;min-width:48px;border:1px solid transparent;background:transparent}
#grid button:hover,#grid button:focus{border-color:#173b48}#detail{border-left:4px solid #1f8274;padding:10px 15px;margin:12px 0;background:#f2f8f7}
footer{margin-top:22px}strong{color:#036952}.tag{font-size:11px;margin-left:7px;border-radius:4px;background:#dcf3e8;color:#146348;padding:2px 5px}
@media(max-width:650px){main{margin-top:14px}section,article{padding:11px}h1{font-size:24px}meter{display:none}th,td{padding:8px 6px}}
</style>
<main>
<header><div><small>PTCG-HEADLESS　/　2026.12.16</small><h1>真实赛事牌表 · 模型循环赛</h1></div>
<div id="lang"><button value="zh-CN">简中</button> <button value="en">英文</button></div></header>
<p id="source"></p>
<div class="top" id="cards"></div>
<section>
<h2>整局策略排名</h2>
<nav><div id="mode"><button value="main">32 次搜索</button> <button value="raw">关闭搜索</button></div>
<div id="pool"><button value="-1">两组等权</button> <button value="0">常规</button> <button value="1">相似构筑</button></div></nav>
<p id="note"></p>
<div class="scroll"><table id="ranks"></table></div>
</section>
<section><h2>逐对得分率 · %</h2>
<p>行对列的得分率。绿色高于 50%，橙色低于 50%。选择单元格查看对应的交手记录。</p>
<div id="detail" aria-live="polite"></div>
<div class="scroll"><table id="grid"></table></div></section>
<section><h2>纯赛事模型与历史模型</h2>
<p id="duel"></p><div class="scroll"><table id="versus"></table></div></section>
<section><h2>搜索次数对照</h2><p id="budget"></p><div class="scroll"><table id="direct"></table></div></section>
<footer><p>每个对手等权，胜得 1 分，平得 0.5 分。每次发牌交换座位，有一局异常则整对作废。区间按共享发牌分组计算，仅反映本次牌表和对手下的抽样波动。此页展示模拟结果，不能外推为真实赛事胜率。</p>
<p>“纯赛事”标记代表本次登记牌表训练链。其他模型有不同训练历史，本次测试全部使用真实牌表。battle 和两代 Zero 均不调用搜索，v1 与第 17 名专精模型仅在简中参赛。</p></footer>
</main>
<script>
const data=__DATA__, $=id=>document.getElementById(id), pct=v=>(v*100).toFixed(2)+'%', ci=r=>r.approx_ci95.map(pct).join(' – ')
let lang='zh-CN', mode='main', pool=-1
const score=r=>pool<0?r.score:r.by_pool[pool]
const head=labels=>'<thead><tr>'+labels.map(l=>'<th>'+l+'</th>').join('')+'</tr></thead>'
const field=(l,x,t)=>'<article><small>'+l+'</small><b>'+x+'</b>'+t+'</article>'
function detail(a,b){
 const r=data[lang][mode].matrix[a][b]
 $('detail').textContent=a+' 对 '+b+'　'+pct(score(r))+'　常规 '+pct(r.by_pool[0])+'　相似 '+pct(r.by_pool[1])+'　两组合计 '+r.wdl.join(' / ')+'（胜 / 平 / 负），剔除 '+r.invalid_pairs+' 对'
}
function draw(){
 const x=data[lang], row=x[mode], t=row.table, winner=x.main.ranking[0], runner=x.main.ranking[1], f=x.confirm.table[winner]
 for(const [id,value] of [['lang',lang],['mode',mode],['pool',String(pool)]]) $(id).querySelectorAll('button').forEach(e=>e.setAttribute('aria-pressed',e.value===value))
 $('source').textContent=lang==='zh-CN'?'福州公开组　·　常规 8 副，相似构筑 10 副　·　14 个策略':'拉斯维加斯大师组　·　常规 32 份，相似构筑 32 份　·　12 个策略'
 const s=x.main.table[winner]
 $('cards').innerHTML=field('32 次搜索 · 全场第一',winner,pct(s.score)+'　约 95% 区间 '+ci(s))
  +field('新发牌复测 · '+winner+' 对 '+runner,pct(f.score),f.wdl.join(' / ')+'（胜 / 平 / 负）<br>约 95% 区间 '+ci(f))
  +field('纯赛事训练链 · 32 次搜索最高',x.main.ranking.find(a=>a.startsWith('real-')),'三种纯赛事策略按全场得分率排序')
 const names=row.ranking.slice().sort((a,b)=>score(t[b])-score(t[a]))
 $('note').textContent='本档两组合计 '+row.scheduled.toLocaleString()+' 局，剔除 '+row.invalid_pairs+' 对。表内按选中组别排序。'
 $('ranks').innerHTML=head(['策略','所选得分率','常规','相似构筑','两组 95% 近似区间','两组胜 / 平 / 负'])+'<tbody>'+names.map((name,i)=>{
   const r=t[name], tag=name.startsWith('real-')?'<span class="tag">纯赛事</span>':''
   return '<tr><td>'+(i+1)+'　'+name+tag+'</td><td><meter max="1" value="'+score(r)+'"></meter><strong>'+pct(score(r))+'</strong></td><td>'+pct(r.by_pool[0])+'</td><td>'+pct(r.by_pool[1])+'</td><td>'+ci(r)+'</td><td>'+r.wdl.join(' / ')+'</td></tr>'
 }).join('')+'</tbody>'
 $('grid').innerHTML=head(['对手编号',...names.map((a,i)=>i+1)])+'<tbody>'+names.map((a,i)=>'<tr><td>'+(i+1)+'　'+a+'</td>'+names.map(b=>{
    if(a===b) return '<td>—</td>'
    const v=score(row.matrix[a][b]), rgb=v>=.5?'36,158,131':'222,127,44'
    return '<td style="background:rgba('+rgb+','+Math.min(.48,Math.abs(v-.5)*1.6)+')"><button title="'+a+' 对 '+b+'" data-a="'+a+'" data-b="'+b+'">'+(v*100).toFixed(1)+'</button></td>'
 }).join('')+'</tr>').join('')+'</tbody>'
 detail(names[0],names[1])
 const pure=x.main.ranking.find(a=>a.startsWith('real-')), old=x.main.ranking.find(a=>!a.startsWith('real-'))
 $('duel').textContent=pure+' 对 '+old+'。两种训练来源各取 32 次搜索循环赛第一名。下表采用独立发牌，得分率从纯赛事模型的角度计算。'
 const compareRow=(label,d)=>'<tr><td>'+label+'</td><td>'+pct(d.score)+'</td><td>'+ci(d)+'</td><td>'+pct(d.by_pool[0])+'</td><td>'+pct(d.by_pool[1])+'</td><td>'+d.wdl.join(' / ')+'</td><td>'+d.invalid_pairs+'</td></tr>'
 const comparisonHead=()=>head(['搜索次数','得分率','约 95% 区间','常规','相似构筑','胜 / 平 / 负','作废对数'])
 $('versus').innerHTML=comparisonHead()+'<tbody>'+compareRow('32 对 32',x.lineage.matrix[pure][old])+compareRow('128 对 128',x.deep.matrix[pure][old])+'</tbody>'
 $('budget').textContent='固定 '+winner+' 的全部权重，比较 0、32、128 次搜索。该表始终取两组等权结果。'
 $('direct').innerHTML=comparisonHead()+'<tbody>'+[[32,0],[128,0],[128,32]].map(([a,b])=>{
   const d=x.budgets.matrix[winner+'@'+a][winner+'@'+b]
   return compareRow(a+' 对 '+b,d)
 }).join('')+'</tbody>'
}
for(const id of ['lang','mode','pool']) $(id).onclick=e=>{
 if(e.target.tagName!=='BUTTON')return
 if(id==='lang')lang=e.target.value
 if(id==='mode')mode=e.target.value
 if(id==='pool')pool=Number(e.target.value)
 draw()
}
$('grid').onclick=e=>{if(e.target.dataset.a) detail(e.target.dataset.a,e.target.dataset.b)}
draw()
</script></html>"""


def render(results):
    data = json.dumps(results, separators=(",", ":"), allow_nan=False).replace(
        "<", r"\u003c"
    )
    return PAGE.replace("__DATA__", data)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("directory", type=Path)
    folder = p.parse_args().directory
    summary = json.loads((folder / "summary.json").read_bytes())
    (folder / "index.html").write_text(render(summary), encoding="utf-8")
