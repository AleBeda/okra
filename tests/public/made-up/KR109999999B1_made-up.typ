// A made-up Korean publication for okra's tests (PLAN 56): the layout of a KR B1, an invented
// invention, owner and number. Built by scripts/made_up_documents.sh.
#set page(paper: "a4", margin: (left: 24mm, right: 21mm, top: 25mm, bottom: 18mm),
  header: text(9pt)[견본(가상의 공보) SAMPLE #h(1fr) 등록특허 10-9999999])
#set text(font: "AppleMyungjo", size: 9.5pt, lang: "ko")
#set par(leading: 7pt, spacing: 9pt, justify: true)
#let g(s) = text(font: "Apple SD Gothic Neo", s)
#let title(s) = { v(4mm); text(10pt, style: "italic", tracking: 2pt, s) }
#line(length: 100%, stroke: 0.6pt)
#grid(columns: (1fr, 1fr), align: horizon,
  text(12pt)[(19) 대한민국특허청(KR)\ (12) 등록특허공보(B1)],
  g[(45) 공고일자 #h(4mm) 2099년01월01일\ (11) 등록번호 #h(4mm) 10-9999999\ (24) 등록일자 #h(4mm) 2098년12월20일])
#line(length: 100%, stroke: 0.6pt)
#set par(justify: false)
#grid(columns: (1fr, 1fr), column-gutter: 6mm,
  [(51) 국제특허분류(Int. Cl.)\ #h(6mm) A47G 25/12 (2006.01) G01F 23/00 (2006.01)\ (21) 출원번호 #h(6mm) 10-2097-9999999\ (22) 출원일자 #h(6mm) 2097년07월01일\ #h(6mm) 심사청구일자 #h(2mm) 2097년08월01일\ (56) 선행기술조사문헌\ #h(6mm) KR1020909999999 A\*\ #h(6mm) \*는 심사관에 의하여 인용된 문헌],
  [(73) 특허권자\ #h(6mm) #g[주식회사 견본제작소]\ #h(6mm) 견본특별시 가상구 견본로 1\ (72) 발명자\ #h(6mm) #g[김견본]\ #h(6mm) 견본특별시 가상구 견본로 1\ (74) 대리인\ #h(6mm) #g[이가상]])
#v(2mm)
전체 청구항 수 : 총 6 항 #h(1fr) 심사관 : #h(3mm) 박가상
#line(length: 100%, stroke: 0.6pt)
(54) 발명의 명칭 #g[우산꽂이 및 그 배수 방법]
#line(length: 100%, stroke: 0.6pt)
#text(style: "italic")[(57) 요 약]

#set par(justify: true)
본 발명은 우산에서 떨어진 물이 넘치기 전에 자동으로 배수할 수 있는 우산꽂이 및 그 배수 방법에 관한 것이다. 본 발명의 일 실시 예에 따른 우산꽂이는, 우산을 지지하는 프레임, 상기 프레임의 아래에 놓이는 물받이, 상기 물받이의 수위를 감지하는 수위 센서 및 상기 수위가 정해진 높이를 넘으면 펌프를 작동시키는 제어부를 포함하는 것을 특징으로 한다.

#text(style: "italic")[대 표 도] - 도1
#let head = polygon(fill: black, (0pt, 0pt), (6pt, 0pt), (3pt, 7pt))
#let down(len: 8mm, label: none) = align(center, box(width: 6pt, height: len, {
  place(center, line(angle: 90deg, length: len - 1mm, stroke: 0.8pt))
  place(center + bottom, head)
  if label != none { place(left + horizon, dx: 10pt, box(width: 12mm, text(9pt, label))) }
}))
#let oval(b) = align(center, rect(radius: 10pt, stroke: 0.8pt, inset: 6pt, b))
#let step(s, b) = grid(columns: (1fr, 62mm, 1fr), align: horizon, align(right, [#s #box(baseline: -3pt, line(length: 6mm, stroke: 0.6pt))]),
  rect(width: 62mm, stroke: 0.8pt, inset: 7pt, align(center, b)), [])
#v(1fr)
#set block(spacing: 2pt)
#oval[시작]
#down()
#step([S110], [물받이의 수위를 감지])
#down()
#step([S120], [수위가 정해진 높이를 넘으면 펌프를 작동])
#down()
#oval[종료]
#v(1fr)
#set block(spacing: 9pt)
#pagebreak()
#title[특허청구의 범위]
#let claim(n, ..parts) = { v(1.5mm); g(strong[청구항 #n]); for p in parts.pos() { parbreak(); p } }
#claim(1, [우산을 지지하는 프레임;], [상기 프레임의 아래에 놓이며, 상기 우산에서 떨어진 물을 받는 물받이;], [상기 물받이의 수위를 감지하는 수위 센서; 및], [상기 수위가 정해진 높이를 넘으면, 상기 물받이의 물을 배출하는 펌프를 작동시키는 제어부를 포함하고,], [상기 제어부는, 상기 수위가 상기 정해진 높이보다 낮은 제2 높이보다 낮아지면 상기 펌프를 정지시키는 것을 특징으로 하는 우산꽂이.])
#claim(2, [삭제])
#claim(3, [제1 항에 있어서,], [상기 프레임의 측면에 배치되어 상기 수위를 표시하는 표시부를 더 포함하는 것을 특징으로 하는 우산꽂이.])
#claim(4, [제3 항에 있어서,], [상기 제어부는, 상기 펌프가 작동하는 동안 상기 표시부를 깜박이게 하는 것을 특징으로 하는 우산꽂이.])
#claim(5, [제1 항에 있어서,], [상기 물받이는 상기 프레임의 앞쪽으로 꺼낼 수 있고, 상기 수위 센서는 상기 물받이가 꺼내진 동안 감지를 멈추는 것을 특징으로 하는 우산꽂이.])
#claim(6, [제1 항에 따른 우산꽂이의 배수 방법에 있어서,], [상기 물받이의 수위를 감지하는 단계;], [상기 수위가 상기 정해진 높이를 넘는지 판단하는 단계; 및], [넘는 것으로 판단되면 상기 펌프를 작동시키는 단계를 포함하는 것을 특징으로 하는 배수 방법.])
#claim(7, [제6 항에 있어서,], [상기 펌프를 작동시킨 후 정해진 시간이 지나도 상기 수위가 낮아지지 않으면 경고음을 내는 단계를 더 포함하는 것을 특징으로 하는 배수 방법.])
#pagebreak()
#align(center, text(12pt, tracking: 6pt)[명세서])
// A paragraph with its number hanging in the left margin.
#let p(n, b) = block(above: 9pt, below: 9pt, grid(columns: (17mm, 1fr), [\[#n\]], b))
#let h2(s) = pad(left: 17mm, title(s))
#h2[기술분야]
#p("0001")[본 발명은 생활용품에 관한 것으로, 더욱 상세하게는 우산에서 떨어진 물을 자동으로 배수할 수 있는 우산꽂이 및 그 배수 방법에 관한 것이다.]
#h2[배경기술]
#p("0002")[비가 오는 날 건물 입구에 놓이는 우산꽂이에는 우산에서 떨어진 물을 받는 물받이가 마련되어 있다. 물받이는 프레임에 가려져 있어 고인 물의 양을 밖에서 보기 어렵다.]
#p("0003")[물받이에 물을 흡수하는 재료를 깔아 둔 우산꽂이도 알려져 있다. 그러나 재료가 흡수할 수 있는 물의 양에는 한계가 있어, 비가 계속 오면 물이 물받이에서 넘쳐 바닥을 적실 수 있다.]
#p("0004")[또한, 관리자가 물받이를 자주 살펴보고 물을 버려야 하므로, 큰 건물에서는 이 일에 많은 시간이 걸린다.]
#h2[발명의 내용]
#h2[해결하려는 과제]
#p("0005")[본 발명의 목적은 물받이의 물이 넘치기 전에 사람의 손을 거치지 않고 배수할 수 있는 우산꽂이 및 그 배수 방법을 제공하는 것이다.]
#h2[과제의 해결 수단]
#p("0006")[상기와 같은 과제를 해결하기 위한 본 발명의 일 실시 예에 따른 우산꽂이는, 프레임, 물받이, 수위 센서, 펌프 및 제어부를 포함한다. 제어부는 수위가 정해진 높이를 넘으면 펌프를 작동시켜 물받이의 물을 배출한다.]
#p("0007")[실시 예에 있어서, 상기 제어부는 수위가 제2 높이보다 낮아지면 펌프를 정지시킨다. 이에 따라 물이 없는 상태에서 펌프가 계속 작동하여 고장 나는 것을 막을 수 있다.]
#h2[발명의 효과]
#p("0008")[본 발명에 따르면, 물받이의 수위에 따라 펌프가 작동하므로 바닥이 젖는 것을 막을 수 있고, 관리자가 물받이를 살펴볼 필요가 없다.]
#h2[도면의 간단한 설명]
#p("0009")[도 1은 본 발명의 배수 방법을 나타내는 흐름도이다.\ 도 2는 본 발명의 다른 실시 예에 따른 배수 방법을 나타내는 흐름도이다.]
#pagebreak()
#h2[발명을 실시하기 위한 구체적인 내용]
#p("0010")[이하, 첨부된 도면을 참조하여 본 발명의 실시 예를 상세히 설명한다. 이하에서 설명하는 실시 예는 본 발명의 이해를 돕기 위한 것이며, 본 발명의 범위를 제한하는 것이 아니다.]
#p("0011")[프레임(2)은 폭 600mm, 높이 500mm의 강철 프레임으로서, 24개의 우산을 지지할 수 있다. 물받이(3)의 깊이는 80mm이며, 플라스틱(plastic)으로 만들어진다.]
#p("0012")[수위 센서(4)는 물받이(3)에 고인 물의 높이를 1초마다 감지한다. 제어부(6)는 물의 높이가 50mm를 넘으면 펌프(5)를 작동시키고, 10mm보다 낮아지면 펌프(5)를 정지시킨다.]
#p("0013")[펌프(5)의 유량은 분당 2.5리터이다. 물받이(3)가 가득 찼을 때 배수에는 약 4분이 걸린다. 펌프(5)는 호스를 통해 건물의 배수구에 연결된다.]
#p("0014")[도 1을 참조하면, 먼저 수위 센서(4)가 물받이(3)의 수위를 감지한다(S110). 수위가 정해진 높이를 넘으면 제어부(6)는 펌프(5)를 작동시킨다(S120).]
#p("0015")[도 2를 참조하면, 제어부(6)는 수위를 감지하고(S210), 수위가 50mm를 넘는지 판단한다(S220). 넘지 않으면 수위를 다시 감지한다. 넘으면 펌프(5)를 작동시킨다(S230).]
#p("0016")[이어서 제어부(6)는 수위가 10mm보다 낮은지 판단하고(S240), 낮으면 펌프(5)를 정지시킨다(S250).]
#p("0017")[표시부(7)는 프레임(2)의 측면에 배치되며, 수위를 세 가지 색으로 표시한다. 수위가 10mm보다 낮으면 초록색, 10mm와 50mm 사이이면 노란색, 50mm를 넘으면 빨간색으로 표시한다.]
#p("0018")[다른 실시 예에서는, 수위 센서(4) 대신에 물받이(3)의 무게를 재는 센서를 사용할 수 있다. 물받이(3)의 무게가 8kg을 넘으면 제어부(6)가 펌프(5)를 작동시킨다.]
#p("0019")[이상에서 본 발명의 바람직한 실시 예를 설명하였으나, 본 발명은 이에 한정되지 않으며, 청구범위에 기재된 범위 안에서 여러 가지로 변경하여 실시할 수 있다.]
#h2[부호의 설명]
#pad(left: 17mm)[2: 프레임 #h(8mm) 3: 물받이 #h(8mm) 4: 수위 센서\ 5: 펌프 #h(8mm) 6: 제어부 #h(8mm) 7: 표시부]
#pagebreak()
#title[도면2]
#v(6mm)
// A flowchart with two decisions, each with its way back, drawn at fixed places (mm).
#let (cx, w) = (82, 62)
#let at(x, y, b) = place(top + left, dx: x * 1mm, dy: y * 1mm, b)
#let seg(x0, y0, x1, y1) = at(0, 0, line(start: (x0 * 1mm, y0 * 1mm), end: (x1 * 1mm, y1 * 1mm), stroke: 0.8pt))
#let into(x, y) = at(x, y, move(dx: -3pt, dy: -7pt, head))
#let sign(s, y) = { at(cx - w / 2 - 22, y - 2, s); seg(cx - w / 2 - 10, y, cx - w / 2, y) }
#let node(y, h, s, b) = { at(cx - w / 2, y, rect(width: w * 1mm, height: h * 1mm, stroke: 0.8pt, align(center + horizon, b))); sign(s, y + h / 2) }
#let decide(y, h, s, b) = {
  at(cx - w / 2, y, polygon(stroke: 0.8pt, (0mm, h / 2 * 1mm), (w / 2 * 1mm, 0mm), (w * 1mm, h / 2 * 1mm), (w / 2 * 1mm, h * 1mm)))
  at(cx - w / 2, y, box(width: w * 1mm, height: h * 1mm, align(center + horizon, b)))
  sign(s, y + h / 2)
}
#let arrow(y0, y1) = { seg(cx, y0, cx, y1 - 1); into(cx, y1) }
#let back(y, to) = { seg(cx + w / 2, y, cx + 50, y); seg(cx + 50, y, cx + 50, to); seg(cx + 50, to, cx + 1, to); at(cx + w / 2 + 3, y - 5, [아니오]) }
#let end(y, b) = at(cx - 10, y, rect(width: 20mm, height: 9mm, radius: 4.5mm, stroke: 0.8pt, align(center + horizon, b)))
#block(width: 100%, height: 190mm, {
  end(0, [시작]); arrow(9, 22)
  node(22, 11, [S210], [물받이의 수위를 감지]); arrow(33, 43)
  decide(43, 28, [S220], [수위가\ 50mm를 넘는가?]); back(57, 15)
  at(cx + 2, 72, [예]); arrow(71, 81)
  node(81, 11, [S230], [펌프를 작동]); arrow(92, 108)
  decide(108, 28, [S240], [수위가\ 10mm보다 낮은가?]); back(122, 100)
  at(cx + 2, 137, [예]); arrow(136, 146)
  node(146, 11, [S250], [펌프를 정지]); arrow(157, 167)
  end(167, [종료])
})
