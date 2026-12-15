"""Le manuel de FluxOS en français. Les blocs sont dans le même ordre dans toutes les langues (voir make_handbook.py).

Le texte est écrit avec des espaces ordinaires ; typo() les remplace par des espaces insécables
devant : ; ? ! » % et après «, selon l’usage français.
"""

M = lambda s: f"<font face='Mono'>{s}</font>"  # noqa: E731

META = {
    "lang": "fr-FR",
    "file": "FluxOS-manuel-fr.pdf",
    "title": "Manuel de FluxOS",
    "subtitle": "Manuel d’utilisation",
    "tagline": "Un système d’exploitation de poche qui fonctionne depuis un dossier, dans le navigateur",
    "status": "État : 15 décembre 2026 · applications bureautiques, export PDF, quatre langues, téléchargement, sauvegarde, recherche, coffre chiffré, tâches, archives zip, musique, livres numériques, mots de passe, actualités",
    "footer": "FluxOS — manuel d’utilisation",
    "contents": "Sommaire",
    "figure": "Figure {n} – {text}",
}

DOC = [
    ("cover",),
    ("toc",),

    # --- 1. Introduction
    ("h1", "1. Qu’est-ce que FluxOS ?"),
    ("p", "FluxOS est un petit environnement de travail portable : un dossier que vous pouvez garder sur une clé USB, un disque "
          "externe ou le disque de n’importe quel ordinateur, et que vous lancez dans votre navigateur. Il possède son propre "
          "bureau, ses fenêtres et ses applications : un gestionnaire de fichiers, un bloc-notes, un agenda, un éditeur "
          "d’images, une calculatrice, un tableur, un traitement de texte, un outil de recherche, une liste de tâches, un gestionnaire d’archives, un lecteur de musique, une liseuse de livres numériques, un gestionnaire de mots de passe et un lecteur d’actualités. Rien à installer, et votre travail reste dans le "
          "dossier : emportez la clé USB sur un autre ordinateur et reprenez là où vous vous étiez arrêté."),
    ("p", "Les applications sont isolées les unes des autres : elles n’accèdent qu’à ce que vous avez autorisé, et aucun "
          "fichier ne sort de FluxOS vers votre ordinateur sans que vous le demandiez (téléchargement, impression)."),
    ("h2", "De quoi avez-vous besoin ?"),
    ("bullets", [
        "<b>Chrome, Edge, Chromium</b> ou un autre navigateur basé sur Chromium, sur un ordinateur de bureau ou un portable. "
        "Ces navigateurs peuvent ouvrir un dossier en écriture. Dans Brave, il faut d’abord l’activer par un réglage "
        "expérimental ; dans Firefox et Safari, FluxOS fonctionne en lecture seule, et les modifications ne sont donc pas "
        "enregistrées.",
        f"Le <b>dossier FluxOS</b> lui-même, qui contient le fichier {M('index.html')}.",
        "Aucune connexion à Internet : FluxOS fonctionne entièrement depuis le dossier.",
    ]),
    ("h2", "Que contient le dossier ?"),
    ("p", "En général, vous n’avez pas besoin de connaître l’organisation du dossier, mais il est utile de savoir où se "
          "trouvent vos documents :"),
    ("keys", [
        ("files/", "Vos <b>documents</b>. Dans l’application Fichiers, ils apparaissent sous le nom « Documents ». C’est là que "
                   "se trouvent, par exemple, les dossiers <i>Jegyzetek</i> (notes) et <i>Képek</i> (images), ainsi que "
                   "<i>.lomtar</i> (la corbeille). Ces noms de dossiers sont les mêmes dans toutes les langues."),
        ("data/", "Les données propres aux applications : les événements du Calendrier, l’historique de la calculatrice, etc."),
        ("apps/", "Les applications. Pour installer une nouvelle application, copiez son dossier ici."),
        ("system/", "Les fichiers système : polices, vos paramètres (langue, taille de l’interface) et les autorisations "
                    "accordées."),
        ('vault/', 'Le <b>coffre</b> chiffré (si vous en avez créé un) : ses fichiers et leurs noms sont chiffrés et illisibles sans le mot de passe.'),
        ("index.html", "C’est lui qui lance FluxOS."),
    ]),
    ("note", "Pour faire une copie de sauvegarde, il suffit de copier tout le dossier FluxOS, ou d’utiliser la page "
             "<b>Sauvegarde</b> de l’application Paramètres (voir le chapitre 6)."),
    ("pb",),

    # --- 2. Démarrage
    ("h1", "2. Démarrage"),
    ("p", f"1. Ouvrez le fichier {M('index.html')} du dossier FluxOS dans Chrome, Edge ou Chromium (par exemple, faites-le "
          "glisser dans la fenêtre du navigateur, ou double-cliquez dessus si c’est votre navigateur par défaut)."),
    ("p", f"2. Cliquez sur <b>Ouvrir le dossier</b> et choisissez le dossier FluxOS (celui qui contient {M('index.html')})."),
    ("p", "3. Le navigateur demande si FluxOS peut modifier les fichiers du dossier. Autorisez-le : sinon, votre travail ne "
          "sera pas enregistré."),
    ("shot", "host:start.png", "L’écran d’accueil", {"width": 10}),
    ("p", "Le navigateur mémorise le dossier : la fois suivante, un bouton <b>Reprendre : &lt;nom du dossier&gt;</b> apparaît, "
          "et vous n’avez pas besoin de le chercher à nouveau. Sur un autre ordinateur ou dans un autre navigateur, il faut le "
          "choisir à nouveau la première fois."),
    ("note", "Avec <b>Ouvrir en lecture seule</b>, vous pouvez consulter le dossier sans rien modifier. La barre des tâches "
             "affiche alors « Lecture seule » pour vous rappeler que les modifications ne sont pas écrites sur le disque."),
    ("note", "<b>Sous Linux :</b> sous Ubuntu, Chromium est généralement installé sous forme de paquet snap, qui ne voit pas "
             "les clés USB par défaut. Si votre clé USB n’apparaît pas dans le sélecteur de dossier, exécutez cette commande "
             f"dans un terminal : {M('sudo snap connect chromium:removable-media')}"),
    ("pb",),

    # --- 3. Bureau
    ("h1", "3. Le bureau et les fenêtres"),
    ("shot", "host:desktop.png", "Le bureau avec les applications, et la barre des tâches en bas"),
    ("p", "Le bureau affiche les icônes des applications, rangées par groupes : Bureautique, Organisation, Fichiers, Lecture et médias, Système. <b>Double-cliquez</b> sur une application pour la lancer. Chaque "
          "application s’ouvre dans sa propre fenêtre :"),
    ("bullets", [
        "Déplacez une fenêtre par sa <b>barre de titre</b>, et redimensionnez-la par son <b>coin inférieur droit</b>.",
        "Le bouton <b>–</b> de la barre de titre masque la fenêtre (l’application reste dans la barre des tâches) ; <b>×</b> "
        "la ferme.",
        "La <b>barre des tâches</b> contient un bouton pour chaque application ouverte : un clic fait passer sa fenêtre au "
        "premier plan, ou la réaffiche si elle était masquée. Le bouton FluxOS tout à gauche affiche le bureau.",
        "À droite de la barre des tâches, vous voyez l’<b>état de l’enregistrement</b> (par exemple « Enregistré ») et "
        "l’<b>horloge</b>.",
        "Les <b>notifications</b> des applications (par exemple un rappel du Calendrier) apparaissent en bas à droite ; un clic "
        "dessus fait apparaître la fenêtre de l’application.",
    ]),
    ("h2", "Si une application ne répond plus"),
    ("p", "Si une application se bloque, FluxOS le remarque et demande dans sa fenêtre quoi faire : <b>Attendre</b> ou "
          "<b>Fermer</b>. Les autres applications continuent de fonctionner normalement, car chacune s’exécute séparément."),
    ("h2", "Autorisations"),
    ("p", "La première fois qu’une application veut accéder à vos documents ou à votre ordinateur, FluxOS vous demande "
          "l’autorisation :"),
    ("shot", "host:permission.png", "Une demande d’autorisation au premier lancement", {"width": 11}),
    ("keys", [
        ("Autoriser", "L’application obtient l’autorisation, et FluxOS s’en souvient (il ne la redemandera pas)."),
        ("Juste cette fois", "L’application l’obtient pour cette session seulement."),
        ("Non", "L’application ne l’obtient pas. Elle démarre quand même, mais ne peut pas faire ce qui nécessiterait "
                "l’autorisation."),
    ]),
    ("p", "Les types d’autorisation sont : <i>lire</i> les documents, les <i>lire et les modifier</i>, les <i>gérer</i> (y "
          "compris la corbeille), <i>modifier les paramètres</i> et la <i>sauvegarde</i> (ces deux-là sont demandées par "
          "l’application Paramètres), ainsi que <i>transmettre des fichiers à l’ordinateur</i> (téléchargement, ouverture et "
          "impression dans le navigateur). Une application qui utilise Internet (Actualités) ne demande pas au démarrage, "
          "mais pour chaque site, avant le premier téléchargement."),
    ("h2", "Ouvrir et enregistrer, « Ouvrir avec »"),
    ("p", "Les applications utilisent les fenêtres d’ouverture et d’enregistrement propres à FluxOS, qui affichent le dossier "
          "Documents. Dans Fichiers, double-cliquez sur un fichier pour l’ouvrir dans l’application correspondante ; si "
          "plusieurs applications peuvent l’ouvrir, FluxOS vous demande laquelle utiliser et, si vous le souhaitez, retient "
          "votre choix."),
    ("cpb", 12),

    # --- 4. Applications
    ("h1", "4. Les applications"),
    ("p", "Toutes les applications sont organisées de la même façon : la barre d’outils en haut, la zone de travail au "
          "milieu, et en bas une barre d’état qui indique ce qui s’est passé (par exemple « Enregistré : … »). Placez le "
          "pointeur de la souris sur un bouton pour afficher une courte explication. Sur Mac, utilisez la touche <b>Cmd</b> "
          "partout où ce manuel indique <b>Ctrl</b>."),

    ("app", "Fichiers", "Parcourir et organiser vos documents : dossiers, copie, déplacement, corbeille, aperçu."),
    ("shot", "app:files-preview.png", "Fichiers : vue en liste, avec l’aperçu du fichier texte sélectionné à droite"),
    ("bullets", [
        "À gauche se trouvent les <b>Emplacements</b> : Documents et Corbeille. Le chemin du dossier s’affiche en haut ; "
        "<b>◀</b> revient en arrière et <b>↑</b> remonte d’un niveau.",
        "Vue <b>Liste</b> ou <b>Icônes</b>. Dans la vue en liste, cliquez sur un en-tête de colonne pour trier (nom, taille, "
        "date de modification).",
        "Cliquez pour sélectionner un élément, Ctrl+clic pour en sélectionner plusieurs. Un clic droit ouvre le menu contextuel.",
        "<b>Nouveau dossier</b>, <b>Renommer</b>, <b>Copier</b> / <b>Couper</b> / <b>Coller</b>, <b>Mettre à la corbeille</b>.",
        "Les éléments supprimés vont dans la <b>Corbeille</b> ; de là, <b>Restaurer</b> les récupère et <b>Vider la "
        "corbeille…</b> les supprime définitivement.",
        "<b>Glisser des fichiers depuis l’ordinateur :</b> faites glisser des fichiers et des dossiers depuis le gestionnaire "
        "de fichiers de votre ordinateur dans la fenêtre ; ils sont copiés dans le dossier ouvert. Si un élément du même nom "
        "existe déjà, la copie reçoit la mention « (2) ».",
        "<b>Aperçu :</b> pour les textes et les images, le contenu s’affiche aussitôt à droite.",
        "<b>Télécharger :</b> le navigateur enregistre le fichier sélectionné sur l’ordinateur sous forme de téléchargement "
        "(généralement dans le dossier Téléchargements). Un dossier ou plusieurs éléments arrivent sous la forme d’un seul "
        "fichier zip.",
        "<b>Ouvrir dans le navigateur :</b> un fichier PDF, une image ou un fichier texte s’ouvre dans un nouvel onglet du "
        "navigateur, d’où vous pouvez aussi l’imprimer.",
        '<b>Compresser en zip</b> (clic droit) : regroupe les fichiers et dossiers sélectionnés dans un nouveau fichier zip, dans le même dossier. Un double-clic sur un fichier zip l’ouvre dans Archives.',
        '<b>Rechercher :</b> tapez des mots dans le champ de recherche en haut à droite et appuyez sur Entrée pour ouvrir l’application Recherche (voir plus bas).',
    ]),
    ("h3", "Le dossier Téléchargements de l’ordinateur"),
    ("p", "Parmi les emplacements, sous « Sur l’ordinateur », vous trouverez <b>Téléchargements</b> : le dossier "
          "Téléchargements de l’ordinateur, où le navigateur range les fichiers téléchargés depuis Internet. La première fois, "
          "associez-le avec <b>Associer…</b> : FluxOS explique ce qui va se passer, puis vous choisissez le dossier "
          "Téléchargements dans le sélecteur de dossier du navigateur."),
    ("shot", "app:files-downloads.png", "Le dossier Téléchargements associé : ouverture, aperçu, copie dans Documents"),
    ("bullets", [
        "Le dossier est en <b>lecture seule</b> : vous pouvez ouvrir et consulter ses fichiers, et les copier avec "
        "<b>Copier</b> (Ctrl+C) puis les coller (Ctrl+V) dans un dossier de Documents. Il est impossible d’y supprimer, de "
        "renommer ou d’enregistrer quoi que ce soit.",
        "Il apparaît aussi comme deuxième emplacement dans les fenêtres d’ouverture des autres applications : vous pouvez "
        "ainsi ouvrir directement un fichier .docx téléchargé dans Document.",
        "<b>Dissocier</b> fait oublier le dossier à FluxOS ; rien ne change dans le dossier lui-même.",
        "Le navigateur mémorise le dossier séparément sur chaque ordinateur : sur un autre ordinateur, il faut l’associer à "
        "nouveau, et parfois le navigateur redemande l’autorisation, même sur le même ordinateur.",
    ]),
    ("keys", [
        ("Entrée / double-clic", "Ouvrir (entrer dans un dossier, ou ouvrir un fichier dans l’application correspondante)"),
        ("Retour arrière", "Remonter d’un niveau"),
        ("Suppr", "Mettre à la corbeille"),
        ("Ctrl+C / Ctrl+X / Ctrl+V", "Copier / couper / coller"),
        ("Ctrl+A", "Tout sélectionner"),
    ]),

    ("h3", 'Le coffre'),
    ("p", 'L’emplacement <b>Coffre</b> permet de conserver des fichiers confidentiels chiffrés : leur contenu comme leurs noms. Si la clé USB est perdue, le coffre est illisible sans le mot de passe. Créez-le d’abord avec <b>Créer le coffre…</b> : FluxOS demande deux fois le mot de passe (au moins 10 caractères ; le mieux est une phrase facile à retenir), puis affiche un <b>code de récupération</b>. Notez-le ou imprimez-le, et conservez-le ailleurs que sur la clé USB.'),
    ("shot", "app:files-vault.png", 'Le coffre ouvert dans Fichiers'),
    ("bullets", [
        '<b>Ouvrir… :</b> vous saisissez le mot de passe dans la fenêtre propre à FluxOS ; les applications ne le voient jamais. Avec <b>Mot de passe oublié…</b>, vous ouvrez le coffre avec le code de récupération et choisissez un nouveau mot de passe.',
        'Dans le coffre ouvert, vous travaillez comme dans Documents : dossiers, renommage, copie vers et depuis le coffre, fichiers glissés depuis l’ordinateur. Ce que vous copiez du coffre vers Documents n’y est plus chiffré.',
        '<b>Supprimer…</b> est définitif dans le coffre (après confirmation) : le coffre n’a pas de corbeille, car une copie y serait non chiffrée.',
        'Les autres applications n’accèdent qu’au fichier du coffre que vous ouvrez depuis Fichiers ou choisissez à l’emplacement <b>Coffre</b> de la fenêtre d’ouverture ou d’enregistrement. Si une application veut un fichier du coffre verrouillé, FluxOS demande le mot de passe.',
        'Le coffre se verrouille avec <b>Verrouiller</b>, avec le cadenas de la barre des tâches, à la fermeture de l’onglet de FluxOS, et tout seul après un moment sans utilisation (5, 10 ou 30 minutes, sur la page <b>Coffre</b> des Paramètres).',
        'Recherche ne cherche pas dans le coffre.',
    ]),
    ("note", 'Le coffre protège son contenu contre quiconque trouve ou copie la clé USB. Il ne protège pas contre un logiciel malveillant qui s’exécute sur l’ordinateur pendant que le coffre est ouvert : sur un ordinateur qui n’est pas le vôtre, ne le laissez ouvert que le temps nécessaire. Si vous perdez le mot de passe et le code de récupération, le contenu du coffre est perdu définitivement.'),

    ("app", 'Recherche', 'Rechercher dans tous vos documents, dans leurs noms comme dans leur texte. L’application peut aussi être lancée depuis le champ de recherche de Fichiers.'),
    ("shot", "app:search.png", 'Recherche : résultats avec le texte trouvé mis en évidence ; les correspondances dans le nom d’abord'),
    ("bullets", [
        'Tapez les mots recherchés ; les résultats se mettent à jour pendant la saisie. Avec plusieurs mots, chacun doit figurer dans le nom ou le texte du fichier.',
        'Par défaut, les majuscules, les minuscules et les accents ne comptent pas : « konyv » trouve aussi « Könyvtári ». Activez <b>Correspondance exacte</b> pour qu’ils comptent.',
        'Le texte est trouvé dans les fichiers .txt, .md, .csv, .docx, .odt, .xlsx et .ods, les autres fichiers (par exemple les images et les PDF) par leur nom.',
        'Cliquez sur un résultat pour ouvrir le fichier dans l’application correspondante.',
        'Au premier lancement, Recherche parcourt tous vos documents et crée un index ; ensuite, elle ne relit que les fichiers modifiés. Elle ne cherche pas dans la corbeille, et dans le dossier Téléchargements de l’ordinateur seulement si vous activez <b>Aussi dans le dossier Téléchargements</b>.',
        'Recherche demande l’autorisation de lire vos documents.',
    ]),

    ("app", "Notes", "Un éditeur de texte simple pour les fichiers .txt et .md, avec des onglets. Les notes sont rangées dans "
                     "le dossier Documents/Jegyzetek."),
    ("shot", "app:editor-find.png", "Notes : la liste des notes à gauche, les onglets et la barre de recherche en haut"),
    ("bullets", [
        "Le contenu du dossier Jegyzetek s’affiche à gauche ; cliquez sur une note pour l’ouvrir dans un nouvel onglet. Un "
        "point (•) sur un onglet signale des modifications non enregistrées.",
        "<b>Rechercher</b> et <b>Remplacer</b> (avec <b>Respecter la casse</b> si besoin), <b>Retour à la ligne</b> activé ou "
        "désactivé.",
        "Chaque onglet a son propre historique d’annulation ; quand vous changez d’onglet, le précédent est enregistré.",
        "Les anciens fichiers texte encodés en Windows-1250 (utilisé pour les langues d’Europe centrale) sont eux aussi lus "
        "correctement ; ils sont enregistrés en UTF-8.",
    ]),
    ("keys", [
        ("Ctrl+N", "Nouvelle note"),
        ("Ctrl+O / Ctrl+S", "Ouvrir / enregistrer"),
        ("Ctrl+F", "Rechercher"),
        ("Alt+Pg.Préc / Alt+Pg.Suiv", "Onglet précédent / suivant"),
        ("Alt+W", "Fermer l’onglet"),
    ]),

    ("app", "Calendrier", "Vues par mois, semaine et jour, événements récurrents, rappels, jours fériés hongrois, import et "
                          "export de fichiers .ics."),
    ("shot", "app:calendar.png", "Le calendrier en vue mensuelle ; à droite, les événements du jour sélectionné"),
    ("bullets", [
        "Vue <b>Mois</b> / <b>Semaine</b> / <b>Jour</b> ; <b>◀ ▶</b> permettent de naviguer, et <b>Aujourd’hui</b> revient à "
        "la date du jour.",
        "<b>Saisie rapide :</b> tapez par exemple « 8:30 Dentiste » dans le champ de droite et appuyez sur Entrée ; "
        "l’événement est ajouté au jour sélectionné.",
        "<b>Détails… :</b> intitulé, date, heure ou toute la journée, <b>Répétition</b> (tous les jours, toutes les semaines, "
        "tous les mois, tous les ans, « toutes les 2 semaines », avec une date de fin) et <b>Rappel</b>.",
        "Pour un événement récurrent, vous pouvez supprimer cette seule occurrence ou toute la série.",
        "Les jours fériés et autres dates particulières de Hongrie s’affichent automatiquement, quelle que soit la langue.",
        "<b>Import…</b> / <b>Export… :</b> fichiers .ics, que Google Agenda, Outlook et les agendas des téléphones "
        "comprennent aussi.",
        "Les rappels s’affichent sous forme de notification sur le bureau de FluxOS, même si le Calendrier n’est pas ouvert ; un clic dessus ouvre le Calendrier. Si l’onglet de FluxOS était fermé, les rappels manqués s’affichent ensemble au prochain démarrage (jusqu’à un jour en arrière).",
    ]),
    ("shot", "app:calendar-edit.png", "Modifier un événement en vue hebdomadaire : répétition et rappel", {"max_h": 9}),
    ("keys", [
        ("Pg.Préc / Pg.Suiv", "Mois, semaine ou jour précédent / suivant"),
        ("Alt+flèches", "Déplacer le jour sélectionné"),
    ]),

    ('app', 'Tâches', 'Une liste de tâches avec échéances et rappels, classées dans vos propres listes.'),
    ('shot', 'app:todo.png', 'Tâches : à gauche les vues et les listes, au milieu les tâches, à droite le détail de la tâche sélectionnée'),
    ("bullets", [
        'Tapez une tâche dans le champ du haut et appuyez sur Entrée. Dans la vue <b>Aujourd’hui</b>, elle est due aujourd’hui ; dans <b>Prochainement</b>, demain ; saisie dans une liste, elle est rangée dans cette liste.',
        '<b>Aujourd’hui</b> affiche les tâches dues aujourd’hui ou avant (une échéance dépassée apparaît en rouge), <b>Prochainement</b> celles des sept jours suivants et <b>Terminé</b> les tâches accomplies. Cliquez sur la case pour terminer une tâche ; un nouveau clic l’annule.',
        'Cliquez sur une tâche pour définir à droite sa note, sa liste, son échéance (le jour et, si besoin, l’heure) et son rappel. Les tâches <b>importantes</b> portent un point d’exclamation et passent en tête parmi celles de même échéance.',
        'Comme ceux du Calendrier, les rappels s’affichent même si Tâches n’est pas ouverte ; cliquez dessus pour ouvrir l’application.',
        'Créez une liste avec <b>+ Nouvelle liste…</b>. Un clic droit sur une liste permet de la renommer, de la supprimer ou de l’enregistrer en fichier .md ou .txt avec <b>Enregistrer dans Documents…</b>.',
    ]),

    ('app', 'Archives', 'Parcourir et extraire le contenu des fichiers zip.'),
    ('shot', 'app:archive.png', 'Archives : un dossier à l’intérieur d’un fichier zip, avec deux éléments sélectionnés'),
    ("bullets", [
        'Double-cliquez sur un fichier zip dans Fichiers pour l’ouvrir, ou choisissez-le dans l’application avec <b>Ouvrir…</b>. Double-cliquez sur un dossier pour y entrer ; cliquez sur les noms de dossier en haut pour revenir en arrière.',
        '<b>Tout extraire :</b> tout le contenu va dans un nouveau dossier, à côté du fichier zip et portant son nom. <b>Extraire la sélection :</b> seulement les fichiers et dossiers sélectionnés (Ctrl+clic pour en sélectionner plusieurs) ; si vous sélectionnez un seul dossier, le nouveau dossier prend son nom.',
        'L’extraction n’écrase jamais rien : si un dossier de ce nom existe déjà, le nouveau reçoit la mention « (2) », « (3) », etc. Le contenu d’un fichier zip du dossier Téléchargements ou du coffre va dans Documents ; avant d’extraire depuis le coffre, l’application vous le demande, car les fichiers en sortent sans chiffrement.',
        'FluxOS ignore les éléments qui pointeraient hors du dossier cible, ainsi que les liens symboliques, et n’extrait jamais un élément au-delà de la taille annoncée par le fichier zip (protection contre les « bombes zip »). 2 Go au maximum peuvent être extraits en une fois. <b>Ignorés</b> donne la liste des éléments laissés de côté.',
        'Seul le format zip est pris en charge : les fichiers zip protégés par un mot de passe, ceux de plus de 4 Go (ZIP64), ainsi que les archives RAR et 7z ne peuvent pas être ouverts.',
    ]),

    ('app', 'Musique', 'Écouter la musique du dossier Documents/Zene, avec une file d’attente.'),
    ('shot', 'app:music.png', 'Musique : la bibliothèque à gauche, la pochette et la file d’attente à droite, les commandes en bas'),
    ("bullets", [
        'La bibliothèque regroupe tous les fichiers audio du dossier <b>Documents/Zene</b>, sous-dossiers compris (mp3, m4a, ogg, opus, flac, wav). L’application crée ce dossier au premier démarrage : copiez-y votre musique. Le titre, l’artiste, l’album et la pochette proviennent des étiquettes des fichiers ; sans étiquette, le nom du fichier devient le titre.',
        'Double-cliquez sur un morceau : la bibliothèque (filtrée par la recherche) passe dans la file d’attente à partir de ce morceau, et la lecture commence. Un clic droit puis <b>Ajouter à la file d’attente</b> place un morceau à la fin de la file. Un fichier audio ouvert par un double-clic dans Fichiers rejoint lui aussi la file, même s’il ne se trouve pas dans le dossier Zene.',
        'En bas : morceau précédent, lecture/pause, morceau suivant, le curseur pour se déplacer dans le morceau ; <b>Aléatoire</b>, <b>Répéter</b> (non / tout / un morceau) et le volume. La barre d’espace lance et arrête aussi la lecture.',
        'La musique continue quand vous réduisez la fenêtre ou passez à un autre onglet du navigateur ; les touches multimédias du clavier et le panneau multimédia du système la commandent aussi. La fermeture de la fenêtre arrête la lecture. La file, le morceau, la position et le volume sont mémorisés : la prochaine fois, la lecture reprend en pause là où vous l’aviez laissée.',
        'Les étiquettes des fichiers M4A et WAV ne sont pas lues : leur nom de fichier sert de titre. La musique du coffre s’arrête quand le coffre se verrouille.',
    ]),

    ('app', 'Livres', 'Lire des livres EPUB, avec une bibliothèque.'),
    ('shot', 'app:books-shelf.png', 'La bibliothèque : le dernier livre lu en premier, avec la part déjà lue', {'max_h': 7.5}),
    ('shot', 'app:books.png', 'Lecture sur papier sépia, avec la table des matières à gauche'),
    ("bullets", [
        'La bibliothèque contient les livres EPUB du dossier <b>Documents/Könyvek</b> (sous-dossiers compris), avec leur couverture. L’application crée ce dossier au premier démarrage. Pour ouvrir un livre rangé ailleurs, utilisez <b>Ouvrir…</b> ou double-cliquez dessus dans Fichiers ; il rejoint lui aussi la bibliothèque.',
        'Pour avancer : flèche droite, Page suivante ou barre d’espace ; pour reculer : flèche gauche ou Page précédente. À la souris, un clic sur les deux tiers droits de la page fait avancer, un clic sur le tiers gauche fait reculer ; la molette tourne aussi les pages. À la fin d’un chapitre, le suivant commence. En bas s’affichent le titre du chapitre, le numéro de page et la part du livre déjà lue.',
        '<b>Sommaire</b> : la table des matières du livre ; un clic sur un titre y mène. <b>+ Signet</b> marque la page que vous lisez, et la liste <b>Signets</b> vous y ramène.',
        '<b>Affichage</b> : taille du texte, police avec ou sans empattement, interligne, et papier clair, sépia ou sombre. Les réglages valent pour tous les livres, et quand vous les modifiez, vous restez au même endroit du texte.',
        'Un clic sur un renvoi vers une note de bas de page affiche la note dans une petite fenêtre ; un lien vers une autre partie du livre y mène. Les adresses Internet ne sont pas ouvertes.',
        'La position de lecture est mémorisée pour chaque livre : ouvert depuis la bibliothèque, il reprend là où vous vous étiez arrêté.',
        'Les livres protégés contre la copie (DRM) ne peuvent pas être ouverts. Les polices et la mise en forme propres au livre (CSS) ne sont pas utilisées : le texte s’affiche de façon simplifiée, dans la police choisie. Parmi les images, JPEG et PNG sont affichés ; les autres sont remplacées par leur description.',
    ]),

    ('app', 'Mots de passe', 'Conserver vos mots de passe dans le coffre chiffré, avec un générateur de mots de passe.'),
    ('shot', 'app:passwords.png', 'Mots de passe : les dossiers à gauche, les entrées au milieu, le détail de l’entrée sélectionnée à droite'),
    ('shot', 'app:passwords-edit.png', 'Pendant la modification : le générateur de mots de passe', {'max_h': 8.5}),
    ("bullets", [
        'Les mots de passe sont conservés dans le <b>coffre</b> : aucune autre application ne les voit, pas même Fichiers. Pour cela, Mots de passe demande une autorisation au premier démarrage. S’il n’y a pas encore de coffre, créez-le dans Fichiers (voir plus haut : Le coffre) ; s’il est verrouillé, Mots de passe propose de l’ouvrir.',
        'Quand le coffre se verrouille (avec <b>Verrouiller</b>, le cadenas de la barre des tâches, ou de lui-même après le délai choisi), les mots de passe disparaissent de l’écran et de la mémoire.',
        '<b>Copier</b> : le mot de passe est copié dans le presse-papiers, et FluxOS l’en efface au bout de 30 secondes. Un double-clic sur une entrée copie aussi son mot de passe. Le nom d’utilisateur et l’adresse web ne sont pas effacés.',
        '<b>+ Nouvelle entrée</b> et <b>Modifier</b> : nom, nom d’utilisateur, mot de passe, adresse web, dossier et note. <b>Générer un mot de passe…</b> crée un mot de passe aléatoire de la longueur et des types de caractères choisis ; la barre colorée indique la robustesse estimée du mot de passe.',
        '<b>Importer…</b> : un fichier CSV exporté depuis Chrome, Edge, Firefox, Bitwarden ou KeePass ; les entrées déjà présentes ne sont pas ajoutées une seconde fois. <b>Exporter…</b> : tous les mots de passe dans un fichier CSV, après un avertissement. Les deux fichiers CSV ne sont pas chiffrés : supprimez-les après usage.',
        'Le navigateur ne permet pas à FluxOS de remplir les champs de connexion des sites web : copiez plutôt le mot de passe.',
    ]),

    ('app', 'Actualités', 'Les actualités des flux RSS et Atom, rangées en dossiers.'),
    ('shot', 'app:news.png', 'Actualités : les sources et dossiers à gauche, les articles au milieu, l’article ouvert à droite'),
    ("bullets", [
        'Au premier lancement, quatre sources d’actualités hongroises figurent dans la liste : Telex, Válasz Online, 24.hu et Hang.hu. Vous pouvez supprimer chacune et en ajouter avec <b>Ajouter…</b>. L’adresse du site suffit (par exemple telex.hu) : l’application trouve son flux.',
        'Actualités n’accède à Internet que par FluxOS. Avant le premier téléchargement depuis un site, FluxOS vous demande si vous l’autorisez (<b>Autoriser</b>, <b>Juste cette fois</b>, <b>Non</b>). Vous pouvez retirer ces autorisations sur la page <b>Internet</b> des Paramètres. Les sites ne reçoivent que la requête nécessaire au téléchargement, sans cookies.',
        'Beaucoup de sites d’actualités ne se laissent pas lire directement par une page lancée depuis un dossier. La source porte alors un point orange, et un avertissement apparaît en haut. Un <b>relais</b> (proxy) aide : un serveur à vous qui télécharge la page demandée et la transmet. Indiquez son adresse sur la page Internet des Paramètres ; n’utilisez qu’un relais de confiance, car il voit chaque adresse téléchargée.',
        'Les actualités se mettent à jour à l’ouverture de l’application, puis toutes les demi-heures, et à tout moment avec <b>Actualiser</b>. Les nombres à gauche sont les articles non lus. <b>Non lus seulement</b> masque ceux déjà lus ; <b>Tout marquer comme lu</b> marque comme lus les articles de la liste.',
        'Cliquez sur un article pour voir son texte à droite, si la source le fournit. <b>Article original</b> l’ouvre sur le site dans un nouvel onglet du navigateur ; les liens du texte s’ouvrent de la même façon. <b>Ajouter aux favoris</b> place l’article dans la liste Favoris (l’étoile au bord droit de l’article dans la liste aussi).',
        'Les images sont désactivées au départ. Activez-les par source avec <b>Images pour cette source</b> ; elles sont alors téléchargées aussi, et le site voit que vous avez ouvert l’article. Les images PNG, JPEG, WebP et GIF sont affichées.',
        'Clic droit sur une source : actualiser, images oui/non, renommer, ranger dans un dossier, supprimer. Le menu <b>OPML</b> importe la liste des sources d’un autre lecteur d’actualités, ou l’enregistre ; un fichier .opml s’ouvre aussi avec Actualités depuis Fichiers.',
        'Les articles sont conservés 30 jours, 500 au plus par source ; les favoris, jusqu’à la suppression de la source.',
    ]),
    ('shot', 'app:settings-internet.png', 'Paramètres › Internet : les sites autorisés pour Actualités, et le relais', {'width': 10.5}),

    ("app", "Photo", "Afficher des images et les retoucher simplement (PNG, JPEG). Les images sont rangées dans le dossier "
                     "Documents/Képek."),
    ("shot", "app:photo-edited.png", "Photo : pendant un recadrage ; à droite, les réglages et la taille"),
    ("bullets", [
        "Outils : <b>Niveaux de gris</b>, <b>Négatif</b>, <b>Pivoter</b>, <b>Retourner</b>, <b>Recadrer</b> (tracez un "
        "rectangle sur l’image).",
        "<b>Réglages :</b> luminosité et contraste avec des curseurs et un aperçu en direct ; <b>Appliquer</b> ou "
        "<b>Annuler</b>.",
        "<b>Taille :</b> redimensionner en pixels, en conservant les proportions.",
        "<b>Enregistrer</b> n’écrase jamais l’original : l’image modifiée est enregistrée à côté, sous un nom se terminant par "
        "<i>-szerk.png</i> (« szerk » est l’abréviation hongroise de « modifié »). <b>Enregistrer sous…</b> écrit en PNG ou "
        "en JPEG.",
        "Les photos prises avec un téléphone sont remises dans le bon sens d’après leurs données EXIF.",
    ]),
    ("keys", [
        ("Ctrl+O / Ctrl+S", "Ouvrir / enregistrer"),
        ("Ctrl+Z", "Annuler"),
    ]),

    ("app", "Calculatrice", "Calcule des expressions, avec un mode scientifique et un historique."),
    ("pair", ["app:calc-basic.png", "app:calc-sci.png"], "La calculatrice en mode standard et en mode scientifique"),
    ("bullets", [
        f"Tapez une expression (par exemple {M('2×cos(60)')}) ou utilisez les boutons, puis appuyez sur Entrée.",
        f"Le résultat s’affiche pendant la saisie. {M('ans')} désigne le résultat précédent.",
        "Mode <b>Scientifique</b> : fonctions trigonométriques (DEG ou RAD), logarithmes, racines, puissances, π, e, "
        "factorielle.",
        "L’historique est conservé ; cliquez sur un résultat antérieur pour le remettre dans le champ de saisie. "
        "<b>Copier</b> place le résultat dans le presse-papiers.",
        "Le séparateur décimal suit la langue de l’interface (la virgule en français), mais la calculatrice accepte toujours "
        "la virgule comme le point.",
    ]),

    ("app", "Tableur", "Un tableur avec des formules. Ouvre les fichiers .xlsx, .ods et .csv ; enregistre en .xlsx et en .csv."),
    ("shot", "app:sheet.png", "Tableur : barre de formule, mise en forme, et en bas les feuilles et la somme de la sélection"),
    ("bullets", [
        f"Les <b>formules</b> commencent par un signe égal : {M('=SOMME(B2:B4)')}, "
        f"{M('=SI(B2&gt;10000;&quot;cher&quot;;&quot;bon marché&quot;)')}. En français, les noms de fonctions et le "
        "point-virgule comme séparateur sont ceux d’Excel en français ; les noms anglais (SUM, IF…) fonctionnent aussi. "
        "Une quarantaine de fonctions sont disponibles : SOMME, MOYENNE, MIN, MAX, NB, NB.SI, SOMME.SI, SI, ET, OU, SIERREUR, "
        "RECHERCHEV, ARRONDI, GAUCHE, DROITE, STXT, CONCATENER, AUJOURDHUI, MAINTENANT, DATE, etc.",
        f"Référence à une autre feuille : {M('=Dépenses!B5')}. Une référence circulaire affiche #CIRC! dans la cellule.",
        "<b>Mise en forme :</b> gras, italique, alignement, couleur de remplissage, formats de nombre (nombre, séparateur de "
        "milliers, pourcentage, monétaire en forints, date).",
        "<b>Trier</b> par ordre croissant ou décroissant. <b>Figer</b> : les lignes au-dessus et les colonnes à gauche de la "
        "cellule sélectionnée restent en place quand vous faites défiler.",
        "<b>Recopie incrémentée :</b> faites glisser le coin inférieur droit de la sélection pour prolonger une série de "
        "nombres, de dates ou de textes comme « Article 1, Article 2… ».",
        "Feuilles : les onglets en bas ; <b>+</b> ajoute une feuille, et un clic droit permet de la renommer ou de la "
        "supprimer.",
        "La <b>somme, la moyenne et le nombre</b> des cellules sélectionnées s’affichent dans la barre d’état.",
        "Les numéros de téléphone (+36 30 …) et les codes commençant par des zéros (0042) restent du texte et ne sont pas "
        "convertis en nombres.",
        "Si le fichier ouvert contient quelque chose que le Tableur ne gère pas (par exemple un graphique ou une macro), un "
        "bandeau vous en avertit, et le fichier est enregistré sous un nouveau nom pour que l’original reste intact.",
    ]),
    ("keys", [
        ("Entrée / Tab", "Vers le bas / vers la droite (avec Maj : en arrière)"),
        ("F2", "Modifier la cellule"),
        ("Suppr", "Effacer le contenu des cellules sélectionnées"),
        ("Ctrl+B / Ctrl+I", "Gras / italique"),
        ("Ctrl+D / Ctrl+R", "Recopier vers le bas / vers la droite"),
        ("Ctrl+Z / Ctrl+Y", "Annuler / rétablir"),
        ("Ctrl+Origine", "Aller à la cellule A1"),
        ("Ctrl+O / Ctrl+S", "Ouvrir / enregistrer"),
    ]),

    ("app", "Document", "Un traitement de texte avec de vraies pages. Ouvre les fichiers .docx et .odt, enregistre en .docx et "
                        "crée des PDF."),
    ("shot", "app:writer.png", "Document : styles, une image, des listes, un paragraphe justifié"),
    ("bullets", [
        "<b>Styles :</b> Normal, Titre, Titre 1–3, Liste à puces, Liste numérotée (la touche Tab décale un élément de liste "
        "vers la droite).",
        "<b>Mise en forme des caractères :</b> gras, italique, souligné, barré, taille de police, couleur ; "
        "<b>alignement :</b> à gauche, centré, à droite, justifié.",
        "Insérer un <b>tableau</b> avec le nombre de lignes et de colonnes voulu ; insérer et supprimer des lignes et des "
        "colonnes.",
        "<b>Image… :</b> insérer une image PNG ou JPEG à la position du curseur.",
        "De vraies <b>pages</b> au format A4 ; un saut de page manuel se fait avec Ctrl+Entrée. La barre d’état indique le "
        "numéro de page ainsi que le nombre de mots et de caractères.",
        "<b>Rechercher</b> et <b>Remplacer</b> (Ctrl+F, Ctrl+H).",
        "Les lettres des polices Liberation ont les mêmes largeurs que celles d’Arial, de Times New Roman et de Courier New : "
        "les documents venant de Word ont donc les mêmes retours à la ligne.",
    ]),
    ("keys", [
        ("Ctrl+B / I / U", "Gras / italique / souligné"),
        ("Ctrl+L / E / R / J", "Aligner à gauche / centrer / aligner à droite / justifier"),
        ("Ctrl+Alt+1…3, Ctrl+Alt+0", "Titre 1–3, Normal"),
        ("Ctrl+Maj+L", "Liste à puces"),
        ("Maj+Entrée", "Retour à la ligne sans nouveau paragraphe"),
        ("Ctrl+Entrée", "Saut de page"),
        ("Ctrl+F / Ctrl+H", "Rechercher / remplacer"),
        ("Ctrl+Z / Ctrl+Y", "Annuler / rétablir"),
    ]),

    ("app", "Paramètres", "La langue de FluxOS, la taille de l’interface, les notifications, le coffre, Internet, la sauvegarde et les informations sur FluxOS."),
    ("shot", "app:settings.png", "Paramètres : la langue de l’interface", {"width": 10.5}),
    ("bullets", [
        "<b>Langue :</b> hongrois, anglais (britannique), allemand ou français. Le changement s’applique immédiatement, même "
        "dans les applications déjà ouvertes.",
        "<b>Taille de l’interface :</b> de 90 à 150 %, pour les écrans à haute ou basse résolution.",
        "<b>Notifications :</b> vous pouvez faire apparaître les rappels aussi dans la zone de notification de l’ordinateur quand un autre onglet du navigateur est ouvert (la première fois, le navigateur demande une autorisation).",
        '<b>Coffre :</b> après combien de temps sans utilisation le coffre se verrouille tout seul (5, 10 ou 30 minutes).',
        '<b>Internet :</b> quelles applications peuvent télécharger depuis quels sites (chaque autorisation peut être retirée), et l’adresse d’un relais à vous (voir Actualités).',
        "<b>Sauvegarde :</b> sauvegarder tout le dossier FluxOS dans un fichier zip sur l’ordinateur, et le restaurer à partir "
        "de celui-ci (voir le chapitre 6).",
        "<b>À propos :</b> la version et les licences des polices fournies.",
        "Changer de langue ne modifie ni le contenu de vos documents ni les formats de fichiers.",
    ]),
    ("pb",),

    # --- 5. Langues
    ("h1", "5. Langues"),
    ("p", "La langue ne change pas seulement les libellés, mais aussi la façon dont les nombres et les dates s’affichent et se "
          "saisissent :"),
    ("keys", [
        ("Hongrois", "2026. december 11. · 2026. 12. 11. · 1 234,5 · =SZUM(A1:A3;2)"),
        ("Anglais (britannique)", "11 December 2026 · 11/12/2026 · 1,234.5 · =SUM(A1:A3,2)"),
        ("Allemand", "11. Dezember 2026 · 11.12.2026 · 1.234,5 · =SUMME(A1:A3;2)"),
        ("Français", "11 décembre 2026 · 11/12/2026 · 1 234,5 · =SOMME(A1:A3;2)"),
    ], (3.6, 13)),
    ("p", "Dans chaque langue, le Tableur utilise les noms de fonctions d’Excel dans cette langue, et les noms anglais "
          "fonctionnent dans toutes les langues. Le fichier contient toujours la forme anglaise standard : un classeur créé en "
          "hongrois calcule donc correctement en allemand ou dans un autre logiciel. Vous pouvez saisir une date sous la forme "
          "AAAA-MM-JJ (2026-12-11) dans toutes les langues."),
    ("note", "En hongrois, le tri suit l’alphabet hongrois (cs, gy, sz, etc. sont des lettres à part entière, et ö vient après "
             "o) ; dans les autres langues, les lettres accentuées sont classées avec leur lettre de base. La semaine commence "
             "partout le lundi. Les jours fériés hongrois du Calendrier et la monnaie « Ft » du Tableur sont les mêmes dans "
             "toutes les langues."),
    ("cpb", 10),

    # --- 6. PDF, impression, téléchargement, sauvegarde
    ("h1", "6. PDF, impression, téléchargement, sauvegarde"),
    ("h2", "PDF depuis Document et Tableur"),
    ("p", "Les deux applications ont un menu <b>PDF ▾</b> dans leur barre d’outils :"),
    ("bullets", [
        "<b>Exporter en PDF… :</b> dans la fenêtre d’enregistrement, donnez un nom au fichier et choisissez son emplacement "
        "dans Documents.",
        "<b>Imprimer… :</b> la fenêtre d’impression du navigateur s’ouvre aussitôt (inutile d’enregistrer un fichier).",
    ]),
    ("p", "Un PDF créé avec <b>Document</b> est identique à ce que vous voyez à l’écran : mêmes pages, mêmes retours à la "
          "ligne, mêmes polices, images et tableaux. Les polices sont incorporées au fichier : le PDF s’affiche donc de la "
          "même façon sur tous les ordinateurs, et son texte peut être recherché et copié."),
    ("p", "Le <b>Tableur</b> répartit la partie remplie de la feuille active sur des pages A4 :"),
    ("bullets", [
        "en orientation portrait si les colonnes tiennent, sinon en paysage ;",
        "si elles ne tiennent toujours pas, il réduit le contenu jusqu’à 60 % au plus, et les colonnes restantes passent sur "
        "d’autres pages ;",
        "les lignes et colonnes <b>figées</b> sont répétées sur chaque page (l’en-tête reste donc toujours visible) ;",
        "s’il y a plusieurs pages, le nom de la feuille et le numéro de page figurent en bas.",
    ]),
    ("h2", "Télécharger sur l’ordinateur et ouvrir dans le navigateur"),
    ("p", "FluxOS garde ses fichiers dans le dossier FluxOS. Si vous avez aussi besoin d’un fichier sur l’ordinateur (par "
          "exemple pour le joindre à un e-mail), sélectionnez-le dans <b>Fichiers</b> et cliquez sur <b>Télécharger</b> : le "
          "navigateur le télécharge comme d’habitude (généralement dans le dossier Téléchargements de l’ordinateur). Un dossier "
          "ou plusieurs éléments arrivent sous la forme d’un seul fichier zip."),
    ("p", "Pour un PDF, une image ou un fichier texte, <b>Ouvrir dans le navigateur</b> affiche le fichier dans un nouvel "
          "onglet ; vous pouvez alors l’imprimer ou l’enregistrer avec les outils habituels du navigateur."),
    ("note", "Pour cela, les applications demandent une autorisation une seule fois (« souhaite transmettre des fichiers à "
             "l’ordinateur »). Si le navigateur bloque le nouvel onglet, FluxOS affiche une notification avec un lien ; "
             "cliquez dessus pour ouvrir l’onglet."),
    ("h2", "Importer des fichiers"),
    ("p", "Pour importer un fichier depuis l’ordinateur, faites-le glisser depuis le gestionnaire de fichiers de l’ordinateur "
          "dans la fenêtre <b>Fichiers</b> de FluxOS. Vous pouvez aussi faire glisser des dossiers avec tout leur contenu. Les "
          "fichiers téléchargés depuis Internet peuvent également être ouverts ou copiés depuis le dossier "
          "<b>Téléchargements</b> associé (voir Fichiers)."),
    ("cpb", 12),
    ("h2", "Sauvegarde et restauration"),
    ("p", "Une clé USB peut se perdre ou tomber en panne : il est donc prudent de faire une sauvegarde de temps en temps. Sur "
          "la page <b>Sauvegarde</b> de l’application <b>Paramètres</b>, <b>Sauvegarder…</b> enregistre tous vos documents "
          "(sans la corbeille) et les données des applications, comme les événements du Calendrier, dans un seul fichier zip sur "
          "l’ordinateur. FluxOS explique d’abord ce qui va se passer, puis vous choisissez l’emplacement du fichier dans la "
          "fenêtre du navigateur ; le nom proposé est par exemple <i>FluxOS-sauvegarde-2026-12-13.zip</i>."),
    ("shot", "app:settings-backup.png", "Paramètres : sauvegarde et restauration", {"width": 12}),
    ("p", "<b>Restaurer…</b> vous permet de choisir un tel fichier zip. La restauration <b>n’écrase jamais rien</b> :"),
    ("bullets", [
        "les documents sauvegardés vont dans un nouveau dossier nommé <i>Restauré &lt;date&gt;</i> dans Documents ; c’est "
        "vous qui décidez ensuite ce que vous remettez à sa place ;",
        "les données d’une application ne sont restaurées que si elle n’en a pas encore (par exemple sur une nouvelle clé "
        "USB) ; FluxOS indique les autres applications et laisse leurs données intactes.",
    ]),
    ("note", "Lors de la première sauvegarde, l’application Paramètres demande une autorisation (« souhaite sauvegarder tout "
             "le dossier FluxOS »). Une sauvegarde peut contenir au plus 4 Go et 65 535 fichiers. En dehors du coffre, la sauvegarde n’est pas "
             "chiffrée : toute personne ayant accès à l’ordinateur peut ouvrir le fichier zip. Le coffre est sauvegardé chiffré ; lors d’une restauration, il ne revient que si le lecteur n’a pas encore de coffre."),
    ("cpb", 10),

    # --- 7. Conseils et questions
    ("h1", "7. Conseils et questions fréquentes"),
    ("qa", [
        ("Où sont mes fichiers ?",
         "Dans le dossier <i>files</i>, à l’intérieur du dossier FluxOS. Vous pouvez aussi y accéder sans FluxOS, avec le "
         "gestionnaire de fichiers de votre ordinateur."),
        ("Puis-je perdre mon travail si je retire la clé USB ?",
         "FluxOS écrit chaque enregistrement immédiatement dans le dossier ; « Enregistré » dans la barre des tâches indique "
         "que tout est sur le disque. Avant de retirer la clé, fermez l’onglet du navigateur et utilisez la fonction "
         "« Retirer le périphérique en toute sécurité » (ou « Éjecter ») de votre ordinateur."),
        ("Sur un autre ordinateur, le bouton Reprendre n’apparaît pas.",
         "Le navigateur mémorise le dossier séparément sur chaque ordinateur. Sur un nouvel ordinateur, cliquez sur "
         "<b>Ouvrir le dossier</b> et choisissez à nouveau le dossier."),
        ("Pourquoi une application demande-t-elle une autorisation ?",
         "Les applications fonctionnent de manière isolée. C’est vous qui accordez l’autorisation, et FluxOS l’enregistre "
         "dans le fichier <i>system/grants.json</i> ; si vous supprimez ce fichier, les applications la redemandent."),
        ("Puis-je ouvrir des fichiers Word et Excel ?",
         "Oui : Document ouvre les fichiers .docx et .odt, et le Tableur les fichiers .xlsx, .ods et .csv. Si un fichier "
         "contient quelque chose qu’ils ne gèrent pas (par exemple une macro, un graphique ou une note de bas de page), ils "
         "vous en avertissent, et le fichier est enregistré sous un nouveau nom pour que l’original soit conservé."),
        ('Et si j’oublie le mot de passe du coffre ?',
         'Dans la fenêtre <b>Ouvrir…</b> du coffre verrouillé, <b>Mot de passe oublié…</b> l’ouvre avec le code de récupération et vous permet de choisir un nouveau mot de passe. Si le code est perdu lui aussi, personne ne peut récupérer le contenu du coffre.'),
        ("Quel navigateur faut-il ?",
         "Chrome, Edge, Chromium ou un autre navigateur basé sur Chromium, sur un ordinateur de bureau ou un portable (dans "
         "Brave, seulement après avoir activé un réglage). Dans Firefox et Safari, FluxOS fonctionne en lecture seule."),
        ("Faut-il une connexion à Internet ?",
         "Non. FluxOS charge tout depuis le dossier. Seule l’application Actualités utilise Internet, et seulement pour les "
         "sites que vous avez autorisés : elle ne leur envoie que la requête nécessaire au téléchargement, sans cookies."),
    ]),
    ("space", 10),
    ("h2", "Prochaines étapes"),
    ("p", "Plus tard, à l’étude : les codes de validation en deux étapes (TOTP) dans Mots de passe."),
]


def typo(t):
    """French spacing: no-break space before : ; ? ! » % and after «."""
    nb = " "
    for a, b in ((" :", nb + ":"), (" ;", nb + ";"), (" ?", nb + "?"), (" !", nb + "!"), (" »", nb + "»"),
                 ("« ", "«" + nb), (" %", nb + "%")):
        t = t.replace(a, b)
    return t


def _fix(x):
    if isinstance(x, str):
        return typo(x)
    if isinstance(x, (list, tuple)):
        return type(x)(_fix(i) for i in x)
    return x


DOC = [_fix(b) if b[0] not in ("shot", "pair") else (b[0], b[1], typo(b[2]), *b[3:]) for b in DOC]
META = {k: (typo(v) if k in ("tagline", "status", "footer", "subtitle", "title") else v) for k, v in META.items()}
