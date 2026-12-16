# Mainland Chinese release dates

**English** · [简体中文](releases-cn.zh-CN.md) · [All guides](../README.md)

`data/releases/zh-CN.json` covers 80 set keys and 5,986 print IDs in the December 14, 2026 snapshot. Of 5,982 dated prints, 5,886 use `salesDate` from [product data](https://github.com/duanxr/PTCG-CHS-Datasets), 46 use official announcements and 50 use Simplified Chinese listings on [Pokémon Wiki](https://wiki.52poke.com/zh-hans/SV-P简体中文版特典卡（TCG）). Check `source` and `basis` for each print. Entries sort by date then ID, with unknown dates last.

## Reading and filtering

- The set key precedes the final `-`. For example, `PROMOSVML02-SV-P-Y89` belongs to `PROMOSVML02-SV-P`. Each `sets` date is the earliest known date among included prints. Check `printings` for staggered releases and promo collections.
- `product_code` identifies the source product. For a print in multiple products use the earliest supported date. `PROMO21` combines promos with individual dates.
- `release_date` is the mainland calendar date of sale, distribution or first redemption. Where announced, use the first redemption day. Check date and `regulation_mark` for each printing before merging. For 241 prints the mark differs from the representative record.
- `legal_from` is the earliest supported Standard date, usually the later of release and mark eligibility. See official notices for [G](https://www.pokemon.cn/tcg/other/17144.html), [H](https://www.pokemon.cn/tcg/other/19843.html), [I](https://www.pokemon.cn/tcg/other/22563.html) and [current Standard](https://www.pokemon.cn/tcg-rules-regulation). J uses the verified November 6, 2026 format page date. [First Partners, wave one](https://www.pokemon.cn/tcg/product/20725.html) and [four Kitakami Ogerpon cards](https://www.pokemon.cn/tcg/product/19697.html) have explicit early approval from release. `legal_source` records the evidence.
- **Historical limits**. This table covers only the current snapshot. Earlier exceptions and event rules are incomplete, particularly for J before November 2026. Conservative dates may follow actual first use. Reconstructing past formats requires further records.
- On December 14, 2026 four prints were still unavailable. The [three Shanghai promos](https://www.pokemon.cn/tcg/event/24869.html) start redemption December 28, 2026 and [Celebratory Fanfare](https://www.pokemon.cn/tcg/event/24951.html) starts January 5, 2027.
- Skip four IDs with `null` dates. [30thP-034 and 035](https://www.pokemon.cn/tcg/event/23993.html) require personal missions, [30thP-040](https://www.pokemon.cn/tcg/event/24711.html) has only an estimated voucher date and [SVP-496](https://www.pokemon.cn/tcg/event/24622.html) awaits finals distribution. All four have other released printings.

## Offline rebuild and review

Use the raw text snapshot matching `upstream_sha256` in `data/zh-CN.meta.json`. The commands need only the Python 3.10+ standard library. When fetching again, refresh the Chinese pool, metadata and release list together and keep the upstream JSON for review.

```sh
python3 tools/releases_cn.py /path/to/ptcg_chs_infos.json --out /tmp/zh-CN-releases.json
cmp data/releases/zh-CN.json /tmp/zh-CN-releases.json
python3 -m unittest discover -s tests -p 'test_releases_cn.py'
```

Verify new promos and early eligibility announcements individually and add exceptions to `tools/releases_cn.py`. The script rejects mismatched digests, missing IDs and conflicting marks for one ID. Leave new aggregated promos undated until evidence is available. After review, omit `--out` to update the repository table.
