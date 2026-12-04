// The layout sample: a page per case the grouping of `livre-layout` meets, each
// under a heading naming it. `nix/layout-sample.nix` typesets it into
// `layout.pdf`.
//
// The prose is from Victor Hugo, « Ceci tuera cela », Notre-Dame de Paris,
// book V, chapter II (Perrotin, 1844), in the public domain, as transcribed by
// French Wikisource.

#set document(title: "Échantillon de mise en page")
#set text(lang: "fr", size: 11pt)
#set page(paper: "a4", margin: 2.5cm)
#set heading(numbering: none)

// 1. Paragraphs apart: justified, no indent, a blank between them.
#[
  #set par(justify: true, first-line-indent: 0pt, spacing: 1.2em)

  = Prose, paragraphes espacés

  Nos lectrices nous pardonneront de nous arrêter un moment pour chercher
  quelle pouvait être la pensée qui se dérobait sous ces paroles énigmatiques
  de l’archidiacre : Ceci tuera cela. Le livre tuera l’édifice.

  À notre sens, cette pensée avait deux faces. C’était d’abord une pensée de
  prêtre. C’était l’effroi du sacerdoce devant un agent nouveau, l’imprimerie.
  C’était l’épouvante et l’éblouissement de l’homme du sanctuaire devant la
  presse lumineuse de Guttemberg. C’était la chaire et le manuscrit, la parole
  parlée et la parole écrite, s’alarmant de la parole imprimée ; quelque chose
  de pareil à la stupeur d’un passereau qui verrait l’ange Légion ouvrir ses
  six millions d’ailes. C’était le cri du prophète qui entend déjà bruire et
  fourmiller l’humanité émancipée, qui voit dans l’avenir l’intelligence saper
  la foi, l’opinion détrôner la croyance, le monde secouer Rome. Pronostic du
  philosophe qui voit la pensée humaine, volatilisée par la presse, s’évaporer
  du récipient théocratique. Terreur du soldat qui examine le bélier d’airain
  et qui dit : La tour croulera. Cela signifiait qu’une puissance allait
  succéder à une autre puissance. Cela voulait dire : La presse tuera l’église.

  Mais sous cette pensée, la première et la plus simple sans doute, il y en
  avait à notre avis une autre, plus neuve, un corollaire de la première, moins
  facile à apercevoir et plus facile à contester, une vue tout aussi
  philosophique, non plus du prêtre seulement, mais du savant et de l’artiste.
  C’était pressentiment que la pensée humaine en changeant de forme allait
  changer de mode d’expression, que l’idée capitale de chaque génération ne
  s’écrirait plus avec la même matière et de la même façon, que le livre de
  pierre, si solide et si durable, allait faire place au livre de papier, plus
  solide et plus durable encore. Sous ce rapport, la vague formule de
  l’archidiacre avait un second sens ; elle signifiait qu’un art allait
  détrôner un autre art. Elle voulait dire : L’imprimerie tuera l’architecture.

  En effet, depuis l’origine des choses jusqu’au quinzième siècle de l’ère
  chrétienne inclusivement, l’architecture est le grand livre de l’humanité,
  l’expression principale de l’homme à ses divers états de développement, soit
  comme force, soit comme intelligence.

  Quand la mémoire des premières races se sentit surchargée, quand le bagage
  des souvenirs du genre humain devint si lourd et si confus que la parole, nue
  et volante, risqua d’en perdre en chemin, on les transcrivit sur le sol de la
  façon la plus visible, la plus durable et la plus naturelle à la fois. On
  scella chaque tradition sous un monument.

  Les premiers monuments furent de simples quartiers de roche que le fer
  n’avait pas touchés, dit Moïse. L’architecture commença comme toute
  écriture. Elle fut d’abord alphabet. On plantait une pierre debout, et
  c’était une lettre, et chaque lettre était un hiéroglyphe, et sur chaque
  hiéroglyphe reposait un groupe d’idées comme le chapiteau sur la colonne.
  Ainsi firent les premières races, partout, au même moment, sur la surface du
  monde entier. On retrouve la pierre levée des Celtes dans la Sibérie d’Asie,
  dans les pampas d’Amérique.

  Plus tard on fit des mots. On superposa la pierre à la pierre, on accoupla
  ces syllabes de granit, le verbe essaya quelques combinaisons. Le dolmen et
  le cromlech celtes, le tumulus étrusque, le galgal hébreu sont des mots.
  Quelques-uns, le tumulus surtout, sont des noms propres. Quelquefois même,
  quand on avait beaucoup de pierre et une vaste plage, on écrivait une phrase.
  L’immense entassement de Karnac est déjà une formule tout entière.
]

#pagebreak()

// 2. Paragraphs indented: their first line set in, no blank between them.
#[
  #set par(
    justify: true,
    first-line-indent: (amount: 1.5em, all: true),
    spacing: 0.65em,
  )

  = Prose, alinéas en retrait

  Enfin on fit des livres. Les traditions avaient enfanté des symboles, sous
  lesquels elles disparaissaient comme le tronc de l’arbre sous son feuillage ;
  tous ces symboles, auxquels l’humanité avait foi, allaient croissant, se
  multipliant, se croisant, se compliquant de plus en plus ; les premiers
  monuments ne suffisaient plus à les contenir, ils en étaient débordés de
  toutes parts ; à peine ces monuments exprimaient-ils encore la tradition
  primitive, comme eux simple, nue et gisante sur le sol. Le symbole avait
  besoin de s’épanouir dans l’édifice.

  L’idée-mère, le verbe, n’était pas seulement au fond de tous ces édifices,
  mais encore dans la forme. Le temple de Salomon, par exemple, n’était point
  simplement la reliure du livre saint, il était le livre saint lui-même. Sur
  chacune de ses enceintes concentriques les prêtres pouvaient lire le verbe
  traduit et manifesté aux yeux, et ils suivaient ainsi ses transformations de
  sanctuaire en sanctuaire jusqu’à ce qu’ils le saisissent dans son dernier
  tabernacle sous sa forme la plus concrète, qui était encore de
  l’architecture, l’arche. Ainsi le verbe était enfermé dans l’édifice, mais
  son image était sur son enveloppe comme la figure humaine sur le cercueil
  d’une momie.

  Et non-seulement la forme des édifices mais encore l’emplacement qu’ils se
  choisissaient révélait la pensée qu’ils représentaient. Selon que le symbole
  à exprimer était gracieux ou sombre, la Grèce couronnait ses montagnes d’un
  temple harmonieux à l’œil, l’Inde éventrait les siennes pour y ciseler ces
  difformes pagodes souterraines portées par de gigantesques rangées
  d’éléphants de granit.

  Ainsi, durant les six mille premières années du monde, depuis la pagode la
  plus immémoriale de l’Indoustan jusqu’à la cathédrale de Cologne,
  l’architecture a été la grande écriture du genre humain. Et cela est
  tellement vrai que non-seulement tout symbole religieux, mais encore toute
  pensée humaine a sa page dans ce livre immense et son monument.
]

#pagebreak()

// 3. Lines aligned otherwise than on the left.
// Their lengths differ widely, so no two lines of a block start at the same
// place.
= Texte centré, puis aligné à droite

#align(center)[
  Ceci tuera cela. \
  Le livre tuera l’édifice, la presse tuera l’église. \
  Elle fut d’abord alphabet.
]

#align(right)[
  L’imprimerie tuera l’architecture. \
  Plus tard on fit des mots. \
  Le livre de pierre allait faire place au livre de papier.
]

#pagebreak()

// 4. Two columns of prose, the left one read before the right one.
= Deux colonnes

#columns(2)[
  #set par(justify: true)

  Toute civilisation commence par la théocratie et finit par la démocratie.
  Cette loi de la liberté succédant à l’unité est écrite dans l’architecture.
  Car, insistons sur ce point, il ne faut pas croire que la maçonnerie ne soit
  puissante qu’à édifier le temple, qu’à exprimer le mythe et le symbolisme
  sacerdotal, qu’à transcrire en hiéroglyphes sur ses pages de pierre les
  tables mystérieuses de la loi. S’il en était ainsi, comme il arrive dans
  toute société humaine un moment où le symbole sacré s’use et s’oblitère sous
  la libre pensée, où l’homme se dérobe au prêtre, où l’excroissance des
  philosophies et des systèmes ronge la face de la religion, l’architecture ne
  pourrait reproduire ce nouvel état de l’esprit humain, ses feuillets, chargés
  au recto, seraient vides au verso, son œuvre serait tronquée, son livre
  serait incomplet. Mais non.

  Prenons pour exemple le moyen âge, où nous voyons plus clair parce qu’il est
  plus près de nous. Durant sa première période, tandis que la théocratie
  organise l’Europe, tandis que le Vatican rallie et reclasse autour de lui les
  éléments d’une Rome faite avec la Rome qui gît écroulée autour du Capitole,
  tandis que le christianisme s’en va recherchant dans les décombres de la
  civilisation antérieure tous les étages de la société et rebâtit avec ses
  ruines un nouvel univers hiérarchique dont le sacerdoce est la clef de voûte,
  on entend sourdre d’abord dans ce chaos, puis on voit peu à peu sous le
  souffle du christianisme, sous la main des barbares, surgir des déblais des
  architectures mortes, grecque et romaine, cette mystérieuse architecture
  romane, sœur des maçonneries théocratiques de l’Égypte et de l’Inde, emblème
  inaltérable du catholicisme pur, immuable hiéroglyphe de l’unité papale. Toute
  la pensée d’alors est écrite en effet dans ce sombre style roman. On y sent
  partout l’autorité, l’unité, l’impénétrable, l’absolu, Grégoire VII ;
  partout le prêtre, jamais l’homme ; partout la caste, jamais le peuple. Mais
  les croisades arrivent. C’est un grand mouvement populaire ; et tout grand
  mouvement populaire, quels qu’en soient la cause et le but, dégage toujours
  de son dernier précipité l’esprit de liberté. Des nouveautés vont se faire
  jour. Voici que s’ouvre la période orageuse des Jacqueries, des Pragueries et
  des Ligues. L’autorité s’ébranle, l’unité se bifurque. La féodalité demande à
  partager avec la théocratie, en attendant le peuple qui surviendra
  inévitablement et qui se fera, comme toujours, la part du lion. _Quia nominor
  leo._ La seigneurie perce donc sous le sacerdoce, la commune sous la
  seigneurie. La face de l’Europe est changée. Eh bien ! la face de
  l’architecture est changée aussi. Comme la civilisation, elle a tourné la
  page, et l’esprit nouveau des temps la trouve prête à écrire sous sa dictée.
  Elle est revenue des croisades avec l’ogive, comme les nations avec la
  liberté.

  L’art cependant marche à pas de géant. Le génie et l’originalité populaires
  font la besogne que faisaient les évêques. Chaque race écrit en passant sa
  ligne sur le livre ; elle rature les vieux hiéroglyphes romans sur le
  frontispice des cathédrales, et c’est tout au plus si l’on voit encore le
  dogme percer çà et là sous le nouveau symbole qu’elle y dépose.
]

#pagebreak()

// 5. Small pieces: a superscript, a footnote and a list.
= Exposant, note et liste

L’architecture fut le grand livre de l’humanité jusqu’au XV#super[e] siècle,
quand vint la presse de Gutenberg#footnote[Que Hugo écrit « Guttemberg ».].
Le livre de pierre avait ses lettres, ses syllabes et ses mots :

- le pilier, qui est une lettre ;
- l’arcade, qui est une syllabe ;
- la pyramide, qui est un mot.
