// A made-up Japanese publication for okra's tests (PLAN 56): the layout of a JP A, an invented
// invention, applicant and number. Built by scripts/made_up_documents.sh.
#let num = "JP 2099-000001 A 2099.1.1"
#set page(paper: "a4", margin: (left: 22mm, right: 34mm, top: 28mm, bottom: 16mm),
  header: context {
    let p = counter(page).get().first()
    set text(9pt)
    grid(columns: (1fr, auto, 1fr), [見本（架空の公報）SAMPLE], if p > 1 [(#p)] else [], align(right, num))
  })
#set text(font: "Hiragino Mincho ProN", size: 10.5pt, lang: "ja")
#set par(leading: 6.6pt, spacing: 6.6pt, justify: false)
// The text as the gazette sets it: 40 characters a line, 50 lines a page, line numbers in the
// right margin every ten lines.
#let text-pages(body) = {
  let lines = body.text.split("\n").map(p => p.clusters().chunks(40).map(c => c.join())).flatten()
  for (k, page) in lines.chunks(50).enumerate() {
    if k > 0 { pagebreak() }
    for (i, l) in page.enumerate(start: 1) {
      block(width: 100%, height: 10.5pt, above: 0pt, below: 3.7pt, {
        l
        if calc.rem(i, 10) == 0 { place(top + right, dx: 14mm, text(8pt, str(i))) }
      })
    }
  }
}
#let g(s) = text(font: "Hiragino Kaku Gothic ProN", s)
#v(4mm)
#grid(columns: (1fr, 1.2fr, 1.1fr), g[(19)日本国特許庁(JP)], g[(12)#text(14pt)[公開特許公報(A)]],
  g[(11)特許出願公開番号\ #text(12pt)[特開2099-000001]\ (P2099-000001A)])
#align(right, g[(43)公開日　令和81年1月1日(2099.1.1)])
#line(length: 100%, stroke: 0.6pt)
#g[(51)Int.Cl.　　　　　　　　　F I\ 　A47G 25/12　(2006.01)　　A47G 25/12　Z]
#v(6mm)
#align(right)[審査請求 未請求 請求項の数 7 OL (全 4 頁)]
#line(length: 100%, stroke: 0.6pt)
#grid(columns: (1.2fr, 1fr), column-gutter: 5mm,
  [(21)出願番号　特願2097-000001(P2097-000001)\ (22)出願日　令和79年7月1日(2097.7.1)],
  [(71)出願人　999999999\ 　株式会社見本製作所\ 　東京都見本区架空町1番1号\ (72)発明者　見本 太郎\ 　東京都見本区架空町1番1号])
#v(4mm)
#line(length: 100%, stroke: 0.6pt)
#g[(54)【発明の名称】傘立て及びその排水方法]
#v(3mm)
#let node(b, ..a) = rect(width: 34mm, stroke: 0.7pt, inset: 5pt, align(center, text(8pt, b)))
#let arrow = align(center, box(height: 6mm, {
  place(center, line(angle: 90deg, length: 6mm, stroke: 0.7pt))
  place(center + bottom, polygon(fill: black, (0pt, 0pt), (4pt, 0pt), (2pt, 5pt)))
}))
#grid(columns: (1fr, 40mm), column-gutter: 8mm,
  [(57)【要約】\ 【課題】傘から落ちた水の量が外から分かり、水があふれる前に排水できる傘立てを提供する。\
   【解決手段】傘立て１は、傘を支える枠体２と、枠体２の下に置かれた受け皿３と、受け皿３の水位を検知する水位センサ４と、水位が所定の高さを超えたときにポンプ５を動かす制御部６とを備える。\ 【選択図】図１],
  align(center)[#align(left)[【図１】]
    #rect(width: 38mm, height: 48mm, stroke: 0.8pt, {
      place(top + center, dy: 6mm, rect(width: 26mm, height: 22mm, stroke: 0.8pt, align(center + horizon)[2]))
      place(bottom + center, dy: -5mm, rect(width: 32mm, height: 8mm, stroke: 0.8pt, align(center + horizon)[3]))
    })])
#pagebreak()
#text-pages(raw("【特許請求の範囲】
【請求項１】
傘を支える枠体と、
前記枠体の下に置かれ、前記傘から落ちた水を受ける受け皿と、
前記受け皿の水位を検知する水位センサと、
前記水位が所定の高さを超えたときに、前記受け皿の水を排出するポンプを動かす制御部と、
を備えることを特徴とする傘立て。
【請求項２】
前記制御部は、前記水位が前記所定の高さより低い第２の高さを下回ったときに、前記ポンプを止めることを特徴とする請求項１に記載の傘立て。
【請求項３】
前記枠体の側面に、前記水位を示す表示部をさらに備えることを特徴とする請求項１又は２に記載の傘立て。
【請求項４】
前記受け皿は、前記枠体から前方に引き出すことができることを特徴とする請求項１に記載の傘立て。
【請求項５】
前記制御部は、前記ポンプが動いている間、前記表示部を点滅させることを特徴とする請求項３に記載の傘立て。
【請求項６】
請求項１に記載の傘立ての排水方法であって、
前記水位を検知するステップと、
前記水位が前記所定の高さを超えたか否かを判定するステップと、
超えたと判定したときに前記ポンプを動かすステップと、
を含むことを特徴とする排水方法。
【請求項７】
前記ポンプを動かしてから所定の時間が経過しても前記水位が下がらないときに、警告音を鳴らすステップをさらに含むことを特徴とする請求項６に記載の排水方法。
【発明の詳細な説明】
【技術分野】
【０００１】
本発明は、傘立て及びその排水方法に関し、特に、傘から落ちた水を自動的に排出する傘立て及びその排水方法に関する。
【背景技術】
【０００２】
雨の日に建物の入口に置かれる傘立てには、傘から落ちた水を受ける受け皿が設けられている。受け皿は枠体の陰にあるため、たまった水の量は外から見えにくい。
【０００３】
受け皿に吸水性の材料を敷いた傘立ても知られている（例えば、特許文献１参照）。しかし、材料が吸う水の量には限りがあり、雨の日が続くと、水が受け皿からあふれて床をぬらすことがある。
【先行技術文献】
【特許文献】
【０００４】
【特許文献１】特開２０９０－９９９９９９号公報
【発明の概要】
【発明が解決しようとする課題】
【０００５】
本発明は、上記の事情に鑑みてなされたものであり、受け皿の水があふれる前に、人の手によらずに排水できる傘立て及びその排水方法を提供することを目的とする。
【課題を解決するための手段】
【０００６】
本発明に係る傘立ては、傘を支える枠体と、枠体の下に置かれた受け皿と、受け皿の水位を検知する水位センサと、水位が所定の高さを超えたときにポンプを動かす制御部とを備える。
【０００７】
制御部は、水位が第２の高さを下回ったときにポンプを止めることが好ましい。これにより、水のない状態でポンプが動き続けることを防ぐことができる。
【発明の効果】
【０００８】
本発明によれば、受け皿の水位に応じてポンプが動くので、床がぬれることを防ぐことができる。また、受け皿を人が見回る必要がない。
【図面の簡単な説明】
【０００９】
【図１】本発明の実施形態に係る傘立ての正面図である。
【図２】同傘立ての制御部の動作を示すフローチャートである。
【発明を実施するための形態】
【００１０】
以下、図面を参照して本発明の実施形態を説明する。図１に示すように、傘立て１は、枠体２、受け皿３、水位センサ４、ポンプ５及び制御部６を備える。
【００１１】
枠体２は、幅６００ｍｍ、高さ５００ｍｍの鋼製の枠であり、２４本の傘を支えることができる。受け皿３の深さは８０ｍｍである。
【００１２】
水位センサ４は、受け皿３の底からの水の高さを１秒ごとに検知する。制御部６は、水の高さが５０ｍｍを超えるとポンプ５を動かし、１０ｍｍを下回るとポンプ５を止める。
【００１３】
ポンプ５の流量は毎分２．５リットルである。受け皿３が満水のとき、排水には約４分かかる。
【００１４】
次に、図２を参照して制御部６の動作を説明する。まず、制御部６は水位を検知し（Ｓ１）、検知した水位を所定の高さと比べる（Ｓ２）。水位が所定の高さを超えていれば、制御部６はポンプ５を動かし（Ｓ３）、水位が第２の高さを下回ればポンプ５を止める（Ｓ４）。
【００１５】
以上、本発明の実施形態を説明したが、本発明はこれに限定されない。例えば、水位センサ４の代わりに、受け皿３の重さを測るセンサを用いてもよい。
【符号の説明】
【００１６】
１　傘立て
２　枠体
３　受け皿
４　水位センサ
５　ポンプ
６　制御部"))
#pagebreak()
#text(10.5pt)[【図２】]
#v(8mm)
#let step(s, b) = grid(columns: (1fr, 60mm, 1fr), align: horizon, align(right, text(9pt)[#s　]), rect(width: 60mm, stroke: 0.9pt, inset: 8pt, align(center, text(10pt, b))), [])
#let down = align(center, box(width: 4pt, height: 10mm, {
  place(center, line(angle: 90deg, length: 9mm, stroke: 0.9pt))
  place(center + bottom, polygon(fill: black, (0pt, 0pt), (6pt, 0pt), (3pt, 7pt)))
}))
#align(center, rect(radius: 12pt, stroke: 0.9pt, inset: 7pt, [開始]))
#down
#step([S1], [水位を検知する])
#down
#step([S2], [水位を所定の高さと比べる])
#down
#step([S3], [ポンプを動かす])
#down
#step([S4], [水位が第２の高さを下回れば止める])
#down
#align(center, rect(radius: 12pt, stroke: 0.9pt, inset: 7pt, [終了]))
