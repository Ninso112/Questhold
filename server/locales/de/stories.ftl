# SPDX-FileCopyrightText: 2026 Questhold contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Beispielaufgabe für die Vorschau des Erzählstils.
preview-chore = Müll rausbringen
preview-chore-details = Der Mülleimer in der Küche ist voll und fängt an zu riechen.

# Abendchronik, wenn die KI nicht verfügbar ist. $heroes ist eine Namensliste, $count die Zahl der Quests.
chronicle-fallback = Die Helden des Tages: { $heroes }. { $count ->
    [one] Eine Quest
   *[other] { $count } Quests
} erledigt, und die Chronik schließt ihre Seiten mit zufriedenem Rascheln.
chronicle-empty = Ein ruhiger Tag im Reich. Das Questbrett spitzt schon die Bleistifte für morgen.
preview-chronicle-quest = Pflanzen gießen

hero-fallback = { $name } hat { $completed ->
    [one] eine Quest
   *[other] { $completed } Quests
} erledigt und bei { $helped } weiteren geholfen. Lieblingstat: { $favorite }.
hero-fallback-new = { $name } bricht gerade erst auf. Die erste Quest wartet schon!

boss-1-name = Der Staubdrache
boss-1-description = Er schläft oben auf dem Schrank und niest Staubwolken über das ganze Reich.
boss-1-defeat = Der Staubdrache flieht und hinterlässt nur glänzende Regale.
boss-2-name = Die Wäschehydra
boss-2-description = Wäscht man eine Socke, tauchen zwei neue auf. Nur eine vereinte Party zähmt ihre Berge.
boss-2-defeat = Gefaltet, sortiert, verstaut: Die Wäschehydra hat alle Köpfe verloren.
boss-3-name = Der Krümelkobold
boss-3-description = Er versteckt sich unter dem Sofa und verstreut Krümel, wo Helden gerade gefegt haben.
boss-3-defeat = Der Krümelkobold packt seinen letzten Krümel ein und verlässt das Haus für immer.
boss-4-name = Der Geschirrgolem
boss-4-description = Ein Turm aus Tellern und Töpfen erhebt sich aus der Spüle und will gespült werden.
boss-4-defeat = Teller um Teller zerfällt der Geschirrgolem zu einem sauberen, stillen Schrank.
boss-5-name = Der Unkrauthexer
boss-5-description = Er wirkt seine grünen Zauber über Garten und Balkonkästen.
boss-5-defeat = Die Zauber des Unkrauthexers welken, der Garten ist wieder frei.
boss-6-name = Der Kramkrake
boss-6-description = Seine Tentakel greifen in jede Schublade und stapeln Dinge auf jeden Stuhl.
boss-6-defeat = Alles wieder an seinem Platz: Der Kramkrake versinkt in der Tiefe.

weekly-fallback = Diese Woche hat die Party { $xp } XP mit { $count ->
    [one] einer Quest
   *[other] { $count } Quests
} verdient. Helden der Woche: { $heroes }.
weekly-empty = Eine ruhige Woche im Reich. Die Quests der nächsten Woche stehen schon Schlange.
