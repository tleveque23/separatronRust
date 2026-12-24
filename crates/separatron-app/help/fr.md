# Aide de Separatron

Separatron sépare un morceau en ses instruments, trouve ses accords et ses paroles, et les fait jouer ensemble pour pratiquer, apprendre ou chanter. Tout se passe sur cet ordinateur.

## Ajouter des morceaux

- **Fichier > Importer…** ajoute des fichiers audio (MP3, WAV, AIFF, M4A, FLAC, CAF). Vous pouvez aussi glisser des fichiers sur la fenêtre. La fenêtre d’importation remplit le titre et l’artiste à partir du fichier (sans le numéro de piste d’un CD au début) ; modifiez-les au besoin et choisissez un préréglage. Le bouton **+** au-dessus de la liste propose les deux sortes d’importation.
- **Fichier > Importer depuis YouTube…** télécharge un morceau à partir d’un lien YouTube ou YouTube Music que vous collez, puis le sépare. Dans Réglages > Moteur, vous pouvez choisir le navigateur dont la session YouTube est utilisée, pour les morceaux qui demandent un compte.
- **Présentation > Trier par…**, ou le bouton de tri au-dessus de la liste, trie les morceaux par date d’ajout, titre, artiste ou durée, en ordre croissant ou décroissant. Récents montre toujours les derniers morceaux en premier.
- Le champ de recherche au-dessus de la liste trouve les morceaux par titre ou par artiste. L’inspecteur (**Présentation > Afficher l’inspecteur**) change le titre, l’artiste et les notes d’un morceau ; **Supprimer le morceau…** le retire, avec Annuler.

## Séparer un morceau

- La première séparation installe le moteur (Python et les modèles). Cela prend quelques minutes, une seule fois.
- Trois préréglages : **Rapide** (6 pistes, moins d’une minute), **Standard** (6 pistes avec de meilleures voix) et **Maximum** (12 pistes : voix principale et chœurs, batterie en détail).
- **Morceau > Séparer** utilise le préréglage du morceau ; **Séparer avec** en choisit un autre. Un seul morceau est séparé à la fois ; les autres attendent leur tour. **Annuler la séparation** l’arrête.

## Écouter et mixer les pistes

- La barre du haut fait jouer le morceau : retour au début, lecture ou pause, boucle, la tête de lecture, le volume et la vitesse (plus lent ou plus rapide sans changer la hauteur). Elle reste en haut, au-dessus des pistes comme des paroles.
- Le volume va jusqu’à 200 % : au-dessus de 100 %, il amplifie un morceau enregistré trop bas. Le **vumètre**, à droite des pistes, montre ce que vous entendez : vert, jaune près du haut, rouge quand c’est trop fort. Dans le rouge, un limiteur écrase les moments les plus forts pour qu’ils ne grésillent pas, mais le son perd de sa vigueur : baissez le volume. Le voyant du haut reste rouge deux secondes ; cliquez dessus pour l’éteindre.
- Chaque piste a son interrupteur (active ou non), **S** (solo : seulement cette piste), son volume et son panoramique. Les parties de la batterie sont regroupées sous Batterie et peuvent être affichées une à une.
- L’icône à côté de la piste **Guitare** (ou **Piste > Séparer les guitares…**, Ctrl+Alt+Maj+G) la sépare en guitares **Acoustique** et **Électrique**, avec une troisième piste, **Reste**, pour ce qui n’appartient à aucune des deux quand on peut l’entendre : ensemble, elles redonnent la piste Guitare. Cela prend quelques minutes, davantage sans carte graphique, et vous pouvez écouter le morceau pendant ce temps. L’icône à côté de **Guitares** les réunit ; les séparer de nouveau est ensuite immédiat. Le résultat dépend du morceau : deux guitares de la même sorte restent ensemble.
- **Cliquez avec le bouton droit sur une piste** pour la renommer, ou pour la sortir de son groupe (Batterie, Guitares) : elle a alors sa propre rangée sous le groupe, et le même menu l’y remet. Un groupe peut aussi être renommé. Un double-clic sur le nom d’une piste la renomme aussi, et le menu **Piste** offre les mêmes choix (Ctrl+Alt+N, Ctrl+Alt+Maj+J). Le nom d’une piste sert aussi dans les exportations ; laissez-le vide pour revenir à son nom d’origine.
- Cliquez ou glissez sur une forme d’onde pour déplacer la tête de lecture. Zoomez pour voir une partie du morceau de près.
- Les menus **Lecture** et **Piste** font tout cela au clavier.

## Tempo, boucle et métronome

- Après une séparation, Separatron trouve les temps du morceau et son tempo, affiché en BPM dans la barre du haut. Cliquez dessus pour choisir un autre tempo : tapez-le, divisez-le ou doublez-le, ou cliquez sur **Taper** au rythme des temps. **Utiliser** revient au tempo trouvé. **Morceau > Trouver le tempo de nouveau** relance la recherche.
- Glissez sur la règle du temps au-dessus des pistes pour choisir une partie à faire jouer en boucle : elle commence et finit sur les temps (maintenez Alt pour s’en détacher). Glissez ses bords pour la redimensionner, ou saisissez-la sur la règle pour la déplacer ; la case **Lire en boucle** la fait jouer encore et encore. Décochée, la partie reste sur la règle, estompée, prête à reprendre. **I** et **O** placent son début et sa fin à la tête de lecture ; **Lecture > Effacer la boucle**, ou un clic droit sur la règle, enlève la partie : **Lire en boucle** fait alors boucler tout le morceau.
- La piste **Métronome**, sous les autres, bat les temps : son interrupteur, son volume et son son (clic, bloc de bois ou bip), le premier temps de chaque mesure plus aigu. Avec le tempo trouvé, il suit les musiciens ; avec un tempo choisi, il garde ce tempo à partir du premier temps. Il reste en mesure à toutes les vitesses.
- **Décompte** (**Lecture > Décompte**, Ctrl+Alt+Maj+B, ou sa case à droite de la ligne de temps) compte 4, 3, 2, 1 aux baguettes avant le départ du morceau, avec un grand chiffre sur la page. Il compte une ou deux mesures au tempo du morceau et à la vitesse choisie, et il a son propre volume, tous deux dans le petit menu à côté de la case (ou sous le tempo). Espace pendant le décompte l’annule.

## Accords

- Après une séparation, Separatron trouve les accords dans les pistes sans voix ni batterie. **Accords** dans la barre d’outils les affiche sous les pistes ; cliquez sur un accord pour y aller.
- Avec les accords affichés, **Diagrammes d’accords**, la case sous les pistes (ou **Présentation > Afficher les diagrammes d’accords**), montre comment jouer chaque accord à la guitare pendant la lecture : l’accord joué au milieu, les précédents et les suivants qui s’estompent de chaque côté. Tirez son bord du haut pour l’agrandir ou la réduire ; cliquez sur un diagramme pour aller à cet accord.
- Cliquez sur un accord dans la rangée du bas pour y aller et amener son diagramme au milieu. Double-cliquez dessus à cet endroit (ou **Morceau > Changer l’accord…**) pour changer l’accord : cherchez-le (Am7, F#m, D/F#) ou choisissez sa note, sa sorte et sa basse, puis passez d’une position du manche à la suivante avec ← et →. **Enregistrer** change l’accord à cet endroit (ou tous les mêmes accords du morceau) et garde la position de cet accord dans le morceau. **Morceau > Revenir aux paroles et accords d’origine…** remet les accords trouvés.
- **Nouvelle position** et **Modifier la position** dessinent votre propre position sur le diagramme : cliquez sur une corde à une case pour y poser un doigt, encore pour le numéroter, et au-dessus du sillet pour laisser une corde à vide ou la rendre muette. Cochez **Barré** pour tenir les cordes d’une case avec un seul doigt : deux points suffisent, les cordes entre eux sont tenues aussi. Vos positions servent à tous les morceaux ; une position de l’app que vous corrigez affiche la vôtre à sa place, et **Rétablir l’originale** la remet.
- **Tonalité** dans la barre d’outils (ou **Morceau > Tonalité**) joue le morceau dans une autre tonalité, jusqu’à six demi-tons plus haut ou plus bas : chaque piste est transposée pendant la lecture, sauf la batterie, et les accords suivent partout. La tonalité entre parenthèses est estimée à partir des accords. Le réglage est gardé avec le morceau, et ses fichiers ne changent pas : **Tonalité d’origine** rend l’enregistrement. Avec un capo en plus, les accords sont les formes à jouer dans la nouvelle tonalité. **Exporter** propose la nouvelle tonalité ou celle d’origine.
- **Capo** met un capodastre sur le morceau : les accords sont affichés comme les formes à jouer avec le capo sur cette case, et le morceau garde sa hauteur. Sous 0, jusqu’à -4, c’est pour une guitare accordée plus bas : à -1, accordée un demi-ton plus bas, un E♭ du morceau s’affiche E.
- **Morceau > Trouver les accords de nouveau** relance la recherche.

## Grille d’accords

- **Grille d’accords** dans la barre d’outils (**Présentation > Grille d’accords**, Ctrl+3) affiche les accords en grille : une case par temps, une barre entre les mesures, quatre mesures par ligne. Un accord est écrit là où il commence ; **N.C.** veut dire pas d’accord. Les temps sont ceux du métronome : un tempo que vous fixez déplace aussi la grille, et avec un capo elle montre les formes à jouer.
- Le temps joué est éclairé et la grille suit le morceau. Cliquez sur un temps pour jouer à partir de là, glissez sur des temps pour les jouer en boucle, double-cliquez sur un accord pour le changer, ou sur une case vide pour y ajouter un accord. Un clic droit sur une case permet de changer, d’ajouter ou de supprimer son accord.
- Les parties du morceau (Intro, Couplet, Refrain…) sont devinées à partir des paroles (les mots chantés plusieurs fois font le refrain) et des accords entendus de nouveau ; des couplets qui se suivent n'en font qu'un.
- Cliquez avec le bouton droit sur une mesure pour **Diviser la section ici**, changer son type, la renommer ou la **Regrouper** avec la précédente ou la suivante. Cliquez sur l'étiquette d'une section pour son panneau (type, nom, regrouper, diviser à la mesure jouée), et glissez l'étiquette pour déplacer le début de la section. Les mêmes actions sont dans **Morceau**.
- **Édition > Annuler le changement de section** (Ctrl+Z) et **Rétablir** (Ctrl+Maj+Z) annulent et rétablissent chaque changement. **Deviner les sections à nouveau…** demande d'abord, puis oublie vos changements.
- **Fichier > Exporter la grille d’accords en PDF** (Ctrl+Alt+P, ou **PDF** dans la barre d’outils de la grille) imprime la grille avec ses sections, sur une ou deux colonnes, à la taille de texte choisie, avec un aperçu.

## Paroles

- **Paroles** dans la barre d’outils affiche les paroles avec les accords au-dessus des mots. La ligne chantée est éclairée et la vue suit le morceau ; cliquez sur une ligne pour jouer à partir de là.
- Les paroles viennent de LRCLIB quand le morceau y est connu (Réglages > Général), sinon elles sont entendues dans les voix. **Morceau > Trouver les paroles de nouveau** relance la recherche.
- Le bouton sous les paroles ouvre les contrôles des pistes : activez ou coupez des pistes et réglez leur volume sans quitter les paroles.

## Modifier les paroles et les accords

- **Modifier** (sur la page des paroles) ouvre l’éditeur. Cliquez sur une ligne pour y écrire ; Retour coupe une ligne, Effacer à son début la joint à la précédente.
- Cliquez sur un accord pour le renommer, le déplacer ou le supprimer ; glissez un accord sur n’importe quelle lettre. Enregistrer garde les changements.
- **Revenir aux paroles et accords d’origine…** remet les paroles ou les accords tels qu’ils ont été trouvés.

## Accordeur

- **Outils > Accordeur** (Ctrl+Maj+T, ou le diapason dans la barre d’outils) accorde une guitare ou un ukulélé avec le micro de l’ordinateur ou une interface audio. Le morceau se met en pause, et le micro n’est ouvert que pendant que l’accordeur est affiché : rien n’est enregistré.
- Choisissez l’accordage en haut : standard, drop D, DADGAD, accordages ouverts, un demi-ton plus bas… et quatre pour le ukulélé. Jouez une corde : l’aiguille montre l’écart, en cents, et l’accordeur dit s’il faut tendre ou détendre la corde. Quand elle est juste, la zone du milieu se remplit en vert, puis une cloche sonne.
- Avec **Auto**, l’accordeur trouve la corde que vous jouez. Cliquez sur une corde à côté de la tête pour rester sur elle.
- Le bouton à côté d’Auto choisit le micro, la tête dessinée, la précision demandée, la durée à tenir la note et la vitesse de l’aiguille.

## Exporter

- **Exporter…** enregistre les pistes une à une ou le mixage des pistes actives, en WAV, FLAC ou AAC.
- **Exporter… > Audacity** crée un projet Audacity avec une piste pour chacune, réglée comme dans le mélangeur, et les accords et les paroles en pistes d’étiquettes. Choisissez **Audacity 3 et 4 (.aup3)**, que les deux ouvrent (Audacity 4 le convertit), ou **Audacity 4 (.aup4)**. **Exporter… > SoundCraft** crée une session SoundCraft dans un nouveau dossier, avec les pistes en WAV 32 bits et les accords et les paroles en marqueurs.
- **Exporter les paroles en PDF ou Word…** enregistre les paroles avec leurs accords, sur une ou deux colonnes, avec la taille de police et les marges choisies. Le PDF est prêt à imprimer. Le document Word (.docx) s’ouvre dans Word, Pages, LibreOffice ou Google Docs, prêt à modifier : toutes les lettres ont la même largeur, donc les accords restent au-dessus de leurs lettres.
- Cette exportation peut ensuite être importée dans une application comme [FretBinder](https://apps.apple.com/ca/app/fretbinder/id6800051428?l=fr-CA), un cartable numérique pour vos partitions, tablatures et grilles d’accords.

## Listes de lecture

- **Fichier > Nouvelle liste de lecture** crée une liste. Ajoutez-y des morceaux avec **Ajouter des morceaux à la liste…**, ou depuis le menu Édition, qui présente les listes où le morceau peut aller.

## Réglages

- **Général** : la langue, la confirmation avant de supprimer, le préréglage par défaut et la recherche des paroles en ligne.
- **Moteur** : où le moteur est installé, son état et Réinstaller ; le navigateur utilisé pour YouTube.
- **Apparence** : clair, sombre ou comme le système, et la couleur d’accentuation.

## Raccourcis clavier

Chaque action a un élément de menu et un raccourci clavier. **Aide > Raccourcis clavier** les présente tous.
