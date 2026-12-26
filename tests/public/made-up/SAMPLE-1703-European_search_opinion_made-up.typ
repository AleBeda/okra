// A made-up office communication for okra's tests (PLAN 56): the layout of a European search
// opinion, about an invented application; no real file, person or document. Built by
// scripts/made_up_documents.sh.
#set page(paper: "a4", margin: (left: 27mm, right: 22mm, top: 47mm, bottom: 25mm),
  header: {
    set text(font: "Arial", 8pt)
    grid(columns: (1.1fr, 1fr, 1.3fr), row-gutter: 6pt,
      [Datum\ Date #h(6mm) #text(10pt)[01.01.2099]\ Date], [Blatt\ Sheet #h(6mm) #text(10pt, context counter(page).display())\ Feuille],
      [Anmelde-Nr.:\ Application No.: #h(3mm) #text(10pt)[99 999 999.9]\ Demande n°:])
    v(1mm)
    line(length: 100%, stroke: 0.7pt)
    align(center, text(9pt, weight: "bold")[SAMPLE, not an EPO document: an invented communication for testing okra])
  },
  footer: { set text(font: "Arial", 7pt); grid(columns: (1fr, 1fr), [EPO Form 1703 01.91TRI], align(right)[SAMPLE]) })
#set text(font: "Arial", 10.5pt, lang: "en")
#set par(leading: 6.5pt, spacing: 11pt)
// A heading, with the gap above it that the forms leave.
#let head(b) = { v(5mm); strong(b) }
#let s(n, b) = grid(columns: (13mm, 1fr), n, b)
The examination is being carried out on the *following application documents*:

#v(2mm)
*Description, Pages*
#grid(columns: (35mm, 1fr), [1-9], [as originally filed])
#v(2mm)
*Claims, Numbers*
#grid(columns: (35mm, 1fr), [1-4], [filed with entry into the European phase])
#v(2mm)
*Drawings, Sheets*
#grid(columns: (35mm, 1fr), [1/2-2/2], [as originally filed])
#v(3mm)
#s[1][Reference is made to the following documents:]
#pad(left: 13mm, grid(columns: (12mm, 1fr), row-gutter: 8pt,
  [D1], [EP 9 999 991 A1 (INVENTED HOLDINGS LTD) 1 April 2090],
  [D2], [US 2091/999992 A1 (SAMPLE JANE) 2 May 2091]))
#v(2mm)
#head[Novelty]
#s[2][Art. 54(1) and (2) EPC]
#s[2.1][The present application does not meet the requirements of Article 52(1) EPC because the subject-matter of claim 1 is not new.]
#s[2.2][D1 discloses (the references in parentheses applying to this document):]
#pad(left: 13mm)[an umbrella stand (figure 1, 10) comprising
- a frame (12) for holding umbrellas,
- a tray (14) under the frame, and
- a sensor (16) for the water level in the tray (paragraph \[0021\]).]
#s[2.3][The feature "a controller" is also disclosed in D1, see paragraph \[0023\]: the switch (18) starts the pump when the water rises above a mark.]
#pagebreak()
#head[Inventive step]
#s[3][Art. 56 EPC]
#s[3.1][Dependent claim 2 differs from D1 in that the pump is stopped at a second, lower level. The technical effect is that the pump does not run dry.]
#s[3.2][The problem to be solved may therefore be regarded as protecting the pump. The solution proposed in claim 2 is known from D2 (paragraph \[0034\]), which describes the same advantages. The skilled person would combine the two documents without inventive skill.]
#s[3.3][Claim 3 concerns a display. This is a mere juxtaposition of known features.]
#head[Clarity]
#s[4][Art. 84 EPC]
#s[4.1][The expression "predetermined height" in claim 1 has no well-recognised meaning. The applicant may wish to consider the following wording:]
#pad(left: 13mm)[a controller which starts the pump when the level is above #strike(stroke: 0.9pt)[a predetermined height] #underline(stroke: 0.8pt, offset: 2pt)[half the depth of the tray].]
#s[4.2][The reference signs of the drawings should be added in parentheses to the claims (Rule 43(7) EPC).]
#head[Further remarks]
#s[5][When filing amended claims the applicant should at the same time bring the description into conformity with them. #underline(stroke: 0.8pt, offset: 2pt)[Handwritten amendments should be avoided.]]
#s[5.1][To meet the requirements of Rule 42(1)(b) EPC, documents D1 and D2 should be identified in the description and the relevant background art discussed.]
