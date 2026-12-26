// A made-up Chinese publication for okra's tests (PLAN 56): the layout of a CN A, an invented
// invention, applicant and number. Built by scripts/made_up_documents.sh.
#let num = "CN 299000001 A"
#let h(s) = text(font: "Heiti SC", s)
#set text(font: "Songti SC", size: 10.5pt, lang: "zh")
#set par(leading: 7pt, spacing: 7pt, first-line-indent: (amount: 2em, all: true), justify: true)
#set page(paper: "a4", margin: (left: 25mm, right: 25mm, top: 26mm, bottom: 24mm))
#set par(first-line-indent: 0pt)
#grid(columns: (1fr, auto), h[(19) 国家知识产权局], text(9pt)[样本（虚构的公布文本）SAMPLE])
#v(6mm)
#align(center, h(text(15pt)[(12) 发明专利申请]))
#v(2mm)
#align(right, h[(10) 申请公布号 #num\ (43) 申请公布日 2099.01.01])
#line(length: 100%, stroke: 0.6pt)
#grid(columns: (1fr, 1fr), column-gutter: 8mm, row-gutter: 4mm,
  [#h[(21) 申请号] 209700000001.X\ #h[(22) 申请日] 2097.07.01\ #h[(71) 申请人] 样本制造有限公司\ 　　　地址 样本市虚构区一号\ #h[(72) 发明人] 张样本　李样本],
  [#h[(51) Int.Cl.]\ 　_A47G 25/12_ (2006.01)\ 　_G01F 23/00_ (2006.01)])
#v(4mm)
#align(right, text(9pt)[权利要求书1页　说明书2页　附图1页])
#line(length: 100%, stroke: 0.6pt)
#let box2(b, w: 58mm) = rect(width: w, stroke: 0.8pt, inset: 6pt, align(center, text(9pt, b)))
#let down = align(center, box(width: 6pt, height: 7mm, {
  place(center, line(angle: 90deg, length: 6mm, stroke: 0.8pt))
  place(center + bottom, polygon(fill: black, (0pt, 0pt), (6pt, 0pt), (3pt, 6pt)))
}))
#grid(columns: (1fr, 70mm), column-gutter: 8mm, [
  #h[(54) 发明名称]\ 　伞架及其排水方法\ #h[(57) 摘要]\
  #set par(first-line-indent: (amount: 2em, all: true))
  本发明公开了一种伞架及其排水方法。该伞架包括：支撑雨伞的框架；接水盘，设置在所述框架的下方；水位传感器，检测所述接水盘的水位；以及控制器，在所述水位超过预定高度时启动水泵。本发明能够在积水溢出之前自动排水。
], [
  #v(3mm)
  #align(center, rect(radius: 10pt, stroke: 0.8pt, inset: 5pt, text(9pt)[开始]))
  #down
  #box2[检测接水盘的水位]
  #down
  #box2[水位超过预定高度时启动水泵]
  #down
  #align(center, rect(radius: 10pt, stroke: 0.8pt, inset: 5pt, text(9pt)[结束]))
])
#set par(first-line-indent: (amount: 2em, all: true))
#let section(name, of) = {
  grid(columns: (1fr, auto, 1fr), align: bottom, text(9pt, num + "　样本 SAMPLE"), h(text(12pt, tracking: 6pt, name)), align(right, text(9pt, of)))
  v(-3pt)
  line(length: 100%, stroke: 0.6pt)
}
#set page(header: context { let p = counter(page).get().first(); if p == 2 { section("权利要求书", "1/1 页") } else if p == 3 { section("说明书", "1/2 页") } else if p == 4 { section("说明书", "2/2 页") } else if p == 5 { section("说明书附图", "1/1 页") } },
  footer: context align(center, text(9pt, str(counter(page).get().first()))))
1.一种伞架，其特征在于，包括：

框架，用于支撑雨伞；

接水盘，设置在所述框架的下方，用于接收从所述雨伞滴落的水；

水位传感器，用于检测所述接水盘的水位；以及

控制器，用于在所述水位超过预定高度时启动水泵，以排出所述接水盘中的水。

2.根据权利要求1所述的伞架，其特征在于，所述控制器在所述水位低于第二高度时停止所述水泵，所述第二高度低于所述预定高度。

3.根据权利要求1或2所述的伞架，其特征在于，所述框架的侧面设置有显示所述水位的显示器。

4.根据权利要求1所述的伞架，其特征在于，所述接水盘能够从所述框架的前方拉出，所述水位传感器在所述接水盘被拉出时停止检测。

5.根据权利要求3所述的伞架，其特征在于，所述控制器在所述水泵运行期间使所述显示器闪烁，以提醒经过的人员。

6.根据权利要求1所述的伞架，其特征在于，所述水泵通过软管与建筑物的排水口连接，所述软管上设置有防止水倒流的单向阀。

7.一种如权利要求1所述的伞架的排水方法，其特征在于，包括以下步骤：

检测所述接水盘的水位；

判断所述水位是否超过所述预定高度；以及

在判断为超过时启动所述水泵，将所述接水盘中的水排出到建筑物的排水口。

8.根据权利要求7所述的排水方法，其特征在于，还包括：在启动所述水泵后经过预定时间而所述水位仍未下降时，发出警报声。
#pagebreak()
#let p(n, b) = par(first-line-indent: 0pt, [\[#n\]　#b])
#let head(b) = { v(3mm); par(first-line-indent: 0pt, h(b)) }
#align(center, h(text(12pt)[伞架及其排水方法]))
#head[技术领域]
#p("0001")[本发明涉及日用品领域，尤其涉及一种能够自动排出积水的伞架及其排水方法。]
#head[背景技术]
#p("0002")[下雨天放置在建筑物入口处的伞架通常设有接水盘，用于接收从雨伞滴落的水。由于接水盘被框架遮挡，从外面很难看到积水的多少。]
#p("0003")[也有在接水盘中铺设吸水材料的伞架。然而，材料的吸水量有限，连续下雨时，水可能从接水盘溢出并弄湿地面，使经过的人滑倒。]
#p("0004")[此外，管理人员需要定期查看接水盘并将水倒掉，在大型建筑物中，这项工作需要花费很多时间。]
#head[发明内容]
#p("0005")[本发明的目的在于克服现有技术的不足，提供一种能够在积水溢出之前自动排水的伞架及其排水方法。]
#p("0006")[为实现上述目的，本发明的伞架包括框架、接水盘、水位传感器、水泵和控制器。控制器在水位超过预定高度时启动水泵，将接水盘中的水排出。]
#p("0007")[优选地，控制器在水位低于第二高度时停止水泵。由此，可以防止水泵在没有水的状态下继续运行而损坏。]
#p("0008")[与现有技术相比，本发明的有益效果是：水泵根据接水盘的水位运行，因此能够防止地面被弄湿，并且不需要管理人员查看接水盘。]
#head[附图说明]
#p("0009")[图1是本发明的排水方法的流程图。]
#head[具体实施方式]
#p("0010")[下面结合附图说明本发明的实施方式。应当理解，这里描述的实施方式仅用于解释本发明，并不用于限定本发明。]
#p("0011")[框架2是宽600mm、高500mm的钢制框架，可以支撑24把雨伞。接水盘3的深度为80mm，由塑料制成。]
#pagebreak()
#p("0012")[水位传感器4每秒检测一次接水盘3中水的高度。水的高度超过50mm时，控制器6启动水泵5；水的高度低于10mm时，控制器6停止水泵5。]
#p("0013")[水泵5的流量为每分钟2.5升。接水盘3装满水时，排水大约需要4分钟。水泵5通过软管与建筑物的排水口连接。]
#p("0014")[下面参照图1说明排水方法。在步骤S101中，水位传感器4检测接水盘3的水位。在步骤S102中，控制器6将检测到的水位与预定高度进行比较。]
#p("0015")[水位超过预定高度时，在步骤S103中，控制器6启动水泵5。随后，在步骤S104中，水位低于第二高度时，控制器6停止水泵5，处理结束。]
#p("0016")[显示器7设置在框架2的侧面，用三种颜色显示水位。水位低于10mm时显示绿色，水位在10mm和50mm之间时显示黄色，水位超过50mm时显示红色。]
#p("0017")[在另一实施方式中，可以用测量接水盘3重量的传感器代替水位传感器4。接水盘3的重量超过8kg时，控制器6启动水泵5。]
#p("0018")[以上所述仅为本发明的优选实施方式，并不用于限制本发明。凡在本发明的精神和原则之内所作的任何修改和等同替换，均应包含在本发明的保护范围之内。]
#pagebreak()
#v(12mm)
#let step(s, b) = grid(columns: (1fr, 58mm, 1fr), align: horizon, align(right, text(9pt)[#s　]), box2(b), [])
#align(center, rect(radius: 10pt, stroke: 0.8pt, inset: 6pt, [开始]))
#down
#step([S101], [检测接水盘的水位])
#down
#step([S102], [将水位与预定高度进行比较])
#down
#step([S103], [启动水泵])
#down
#step([S104], [水位低于第二高度时停止水泵])
#down
#align(center, rect(radius: 10pt, stroke: 0.8pt, inset: 6pt, [结束]))
#v(8mm)
#align(center)[图1]
