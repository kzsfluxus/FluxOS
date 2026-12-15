// FluxOS host — the host's own texts in the interface languages.
// The Hungarian text is the key; a missing translation shows the Hungarian.
// German uses "Sie" and French "vous", as usual for public software.
// Classic script: sets window.FluxI18n.
'use strict';
(() => {
  const LANGS = ['hu', 'en', 'de', 'fr'];
  const LOCALES = { hu: 'hu-HU', en: 'en-GB', de: 'de-DE', fr: 'fr-FR' };

  // [hu, en, de, fr]
  const TEXTS = [
    ['A széf nyitva van — kattints a bezáráshoz', 'The vault is open — click to lock it', 'Der Tresor ist geöffnet – zum Sperren klicken', 'Le coffre est ouvert — cliquez pour le verrouiller'],
    ['Széf', 'Vault', 'Tresor', 'Coffre'],
    ['A(z) „{0}” app a széfben lévő fájlt szeretné használni. Add meg a széf jelszavát.', 'The app “{0}” would like to use a file in the vault. Enter the vault’s password.', 'Die App „{0}“ möchte eine Datei im Tresor verwenden. Geben Sie das Passwort des Tresors ein.', 'L’application « {0} » souhaite utiliser un fichier du coffre. Saisissez le mot de passe du coffre.'],
    ['Add meg a széf jelszavát.', 'Enter the vault’s password.', 'Geben Sie das Passwort des Tresors ein.', 'Saisissez le mot de passe du coffre.'],
    ['Jelszó', 'Password', 'Passwort', 'Mot de passe'],
    ['Elfelejtett jelszó…', 'Forgot password…', 'Passwort vergessen…', 'Mot de passe oublié…'],
    ['Kinyitás', 'Open', 'Öffnen', 'Ouvrir'],
    ['Ellenőrzés…', 'Checking…', 'Wird geprüft…', 'Vérification…'],
    ['Hibás jelszó. Túl sok próbálkozás: a következő előtt várni kell.', 'Wrong password. Too many attempts: you have to wait before the next one.', 'Falsches Passwort. Zu viele Versuche: Vor dem nächsten müssen Sie warten.', 'Mot de passe incorrect. Trop de tentatives : il faut attendre avant la suivante.'],
    ['Hibás jelszó.', 'Wrong password.', 'Falsches Passwort.', 'Mot de passe incorrect.'],
    ['A széf nem olvasható: sérült vagy megváltozott.', 'The vault cannot be read: it is damaged or has been changed.', 'Der Tresor kann nicht gelesen werden: Er ist beschädigt oder wurde verändert.', 'Le coffre est illisible : il est endommagé ou a été modifié.'],
    ['Elfelejtett jelszó', 'Forgotten password', 'Passwort vergessen', 'Mot de passe oublié'],
    ['Add meg a széf létrehozásakor kapott helyreállítási kódot, és válassz új jelszót.', 'Enter the recovery code you got when the vault was created, and choose a new password.', 'Geben Sie den Wiederherstellungscode ein, den Sie beim Anlegen des Tresors erhalten haben, und wählen Sie ein neues Passwort.', 'Saisissez le code de récupération reçu lors de la création du coffre, puis choisissez un nouveau mot de passe.'],
    ['Helyreállítási kód', 'Recovery code', 'Wiederherstellungscode', 'Code de récupération'],
    ['Új jelszó', 'New password', 'Neues Passwort', 'Nouveau mot de passe'],
    ['Új jelszó még egyszer', 'New password again', 'Neues Passwort wiederholen', 'Confirmer le nouveau mot de passe'],
    ['Vissza', 'Back', 'Zurück', 'Retour'],
    ['Ez nem helyreállítási kód (24 karakter, például ABCD-EFGH-…).', 'This is not a recovery code (24 characters, for example ABCD-EFGH-…).', 'Das ist kein Wiederherstellungscode (24 Zeichen, zum Beispiel ABCD-EFGH-…).', 'Ce n’est pas un code de récupération (24 caractères, par exemple ABCD-EFGH-…).'],
    ['Ez a kód nem nyitja ezt a széfet.', 'This code does not open this vault.', 'Dieser Code öffnet diesen Tresor nicht.', 'Ce code n’ouvre pas ce coffre.'],
    ['Széf létrehozása', 'Create a vault', 'Tresor anlegen', 'Créer un coffre'],
    ['A széfben lévő fájlokat (a nevüket is) titkosítva tárolja a FluxOS; csak a jelszóval vagy a helyreállítási kóddal lehet kinyitni. Ha mindkettő elvész, a tartalma végleg elvész.', 'FluxOS keeps the files in the vault (their names too) encrypted; only the password or the recovery code can open it. If both are lost, its contents are lost for good.', 'FluxOS speichert die Dateien im Tresor (auch ihre Namen) verschlüsselt; nur das Passwort oder der Wiederherstellungscode kann ihn öffnen. Gehen beide verloren, ist der Inhalt endgültig verloren.', 'FluxOS conserve chiffrés les fichiers du coffre (y compris leurs noms) ; seul le mot de passe ou le code de récupération peut l’ouvrir. Si les deux sont perdus, son contenu est perdu définitivement.'],
    ['Jelszó (legalább {0} karakter; jól megjegyezhető mondat a legjobb)', 'Password (at least {0} characters; a sentence you can remember is best)', 'Passwort (mindestens {0} Zeichen; am besten ein Satz, den Sie sich gut merken können)', 'Mot de passe (au moins {0} caractères ; le mieux est une phrase facile à retenir)'],
    ['Jelszó még egyszer', 'Password again', 'Passwort wiederholen', 'Confirmer le mot de passe'],
    ['Létrehozás', 'Create', 'Anlegen', 'Créer'],
    ['Létrehozás…', 'Creating…', 'Wird angelegt…', 'Création…'],
    ['Ha elfelejted a jelszót, ezzel a kóddal nyithatod ki a széfet. Írd le vagy nyomtasd ki, és tartsd a pendrive-tól külön helyen. A FluxOS többé nem mutatja meg.', 'If you forget the password, this code opens the vault. Write it down or print it, and keep it somewhere other than the USB stick. FluxOS will not show it again.', 'Wenn Sie das Passwort vergessen, öffnet dieser Code den Tresor. Schreiben Sie ihn auf oder drucken Sie ihn aus, und bewahren Sie ihn getrennt vom USB-Stick auf. FluxOS zeigt ihn nicht noch einmal an.', 'Si vous oubliez le mot de passe, ce code ouvre le coffre. Notez-le ou imprimez-le, et conservez-le ailleurs que sur la clé USB. FluxOS ne l’affichera plus.'],
    ['Nyomtatás…', 'Print…', 'Drucken…', 'Imprimer…'],
    ['Leírtam vagy kinyomtattam a kódot', 'I have written down or printed the code', 'Ich habe den Code aufgeschrieben oder ausgedruckt', 'J’ai noté ou imprimé le code'],
    ['Kész', 'Done', 'Fertig', 'Terminé'],
    ['FluxOS széf – helyreállítási kód', 'FluxOS vault – recovery code', 'FluxOS-Tresor – Wiederherstellungscode', 'Coffre FluxOS – code de récupération'],
    ['A széf jelszavának módosítása', 'Change the vault’s password', 'Passwort des Tresors ändern', 'Modifier le mot de passe du coffre'],
    ['A fájlokat nem kell újra titkosítani, csak a kulcsukat zárja az új jelszó. A helyreállítási kód ugyanaz marad.', 'The files do not have to be encrypted again: the new password only locks their key. The recovery code stays the same.', 'Die Dateien müssen nicht neu verschlüsselt werden: Das neue Passwort sichert nur ihren Schlüssel. Der Wiederherstellungscode bleibt gleich.', 'Les fichiers n’ont pas besoin d’être chiffrés à nouveau : le nouveau mot de passe protège seulement leur clé. Le code de récupération reste le même.'],
    ['Jelenlegi jelszó', 'Current password', 'Aktuelles Passwort', 'Mot de passe actuel'],
    ['Módosítás', 'Change', 'Ändern', 'Modifier'],
    ['A jelszó legalább {0} karakter legyen.', 'The password must be at least {0} characters long.', 'Das Passwort muss mindestens {0} Zeichen lang sein.', 'Le mot de passe doit comporter au moins {0} caractères.'],
    ['A két jelszó nem egyezik.', 'The two passwords do not match.', 'Die beiden Passwörter stimmen nicht überein.', 'Les deux mots de passe ne correspondent pas.'],
    ['gyenge', 'weak', 'schwach', 'faible'],
    ['közepes', 'fair', 'mittel', 'moyen'],
    ['erős', 'strong', 'stark', 'fort'],
    ['Erősség: {0}', 'Strength: {0}', 'Stärke: {0}', 'Robustesse : {0}'],
    ['{0} elmulasztott emlékeztető', '{0} missed reminders', '{0} verpasste Erinnerungen', '{0} rappels manqués'],
    ['Értesítések', 'Notifications', 'Benachrichtigungen', 'Notifications'],
    ['Ez a böngésző nem tud értesítést küldeni a gép értesítési sávjába.', 'This browser cannot send notifications to the computer’s notification area.', 'Dieser Browser kann keine Benachrichtigungen an den Benachrichtigungsbereich des Computers senden.', 'Ce navigateur ne peut pas envoyer de notifications dans la zone de notification de l’ordinateur.'],
    ['A böngésző nem engedélyezte az értesítéseket. A böngésző webhelybeállításaiban engedélyezheted.', 'The browser did not allow notifications. You can allow them in the browser’s site settings.', 'Der Browser hat Benachrichtigungen nicht erlaubt. Sie können sie in den Website-Einstellungen des Browsers erlauben.', 'Le navigateur n’a pas autorisé les notifications. Vous pouvez les autoriser dans les paramètres du site du navigateur.'],
    ['A(z) „{0}” app biztonsági mentést szeretne készíteni a teljes FluxOS-mappáról (dokumentumok és appadatok), és vissza is állíthatna egy mentést új mappába.',
      'The app “{0}” would like to back up the whole FluxOS folder (documents and app data), and could restore a backup into a new folder.',
      'Die App „{0}“ möchte den gesamten FluxOS-Ordner sichern (Dokumente und App-Daten) und könnte eine Sicherung in einen neuen Ordner wiederherstellen.',
      'L’application « {0} » souhaite sauvegarder tout le dossier FluxOS (documents et données des applications) et pourrait restaurer une sauvegarde dans un nouveau dossier.'],
    ['mentés', 'backup', 'Sicherung', 'sauvegarde'],
    ['{0} — internet', '{0} — internet', '{0} — Internet', '{0} — Internet'],
    ['A(z) „{0}” app adatokat szeretne letölteni erről a webhelyről: {1}',
      'The app “{0}” would like to download data from this site: {1}',
      'Die App „{0}“ möchte Daten von dieser Website herunterladen: {1}',
      'L’application « {0} » souhaite télécharger des données depuis ce site : {1}'],
    ['A kapcsolat titkosítatlan (http).', 'The connection is not encrypted (http).', 'Die Verbindung ist unverschlüsselt (http).', 'La connexion n’est pas chiffrée (http).'],
    ['Megnyitás új lapon', 'Open in a new tab', 'In neuem Tab öffnen', 'Ouvrir dans un nouvel onglet'],
    ['A(z) „{0}” app a széfben szeretné tárolni a saját adatait (például jelszavakat). Ezeket csak ez az app látja, és csak nyitott széf mellett.',
      'The app “{0}” would like to keep its own data in the vault (passwords, for example). Only this app sees it, and only while the vault is open.',
      'Die App „{0}“ möchte ihre eigenen Daten im Tresor ablegen (zum Beispiel Passwörter). Nur diese App sieht sie, und nur bei geöffnetem Tresor.',
      'L’application « {0} » souhaite conserver ses propres données dans le coffre (des mots de passe, par exemple). Seule cette application les voit, et uniquement quand le coffre est ouvert.'],
    ['Biztonsági mentés', 'Backup', 'Sicherung', 'Sauvegarde'],
    ['A FluxOS a dokumentumaidat és az appok adatait egy zip-fájlba menti a gépre (a lomtár nélkül). A következő ablakban válaszd ki, hová kerüljön.',
      'FluxOS saves your documents and the apps’ data to a zip file on the computer (without the bin). In the next window, choose where it goes.',
      'FluxOS speichert Ihre Dokumente und die Daten der Apps in einer ZIP-Datei auf dem Computer (ohne Papierkorb). Wählen Sie im nächsten Fenster den Speicherort.',
      'FluxOS enregistre vos documents et les données des applications dans un fichier zip sur l’ordinateur (sans la corbeille). Dans la fenêtre suivante, choisissez l’emplacement.'],
    ['Mentés helye…', 'Choose location…', 'Speicherort…', 'Emplacement…'],
    ['A mentés nem sikerült', 'The backup failed', 'Die Sicherung ist fehlgeschlagen', 'La sauvegarde a échoué'],
    ['A mentés legfeljebb 4 GB és 65 535 fájl lehet.', 'A backup can be at most 4 GB and 65,535 files.', 'Eine Sicherung darf höchstens 4 GB und 65.535 Dateien umfassen.', 'Une sauvegarde peut contenir au plus 4 Go et 65 535 fichiers.'],
    ['Visszaállítás {0}', 'Restored {0}', 'Wiederhergestellt {0}', 'Restauré {0}'],
    ['Visszaállítás mentésből', 'Restore from a backup', 'Aus einer Sicherung wiederherstellen', 'Restaurer une sauvegarde'],
    ['Válaszd ki a mentés zip-fájlját. A FluxOS semmit sem ír felül: a dokumentumok egy új, „{0}” nevű mappába kerülnek, az appok adatai pedig csak azoknál az appoknál töltődnek vissza, amelyeknek még nincsenek adataik.',
      'Choose the backup’s zip file. FluxOS overwrites nothing: the documents go into a new folder called “{0}”, and app data is restored only for apps that have no data yet.',
      'Wählen Sie die ZIP-Datei der Sicherung. FluxOS überschreibt nichts: Die Dokumente kommen in einen neuen Ordner „{0}“, und App-Daten werden nur für Apps wiederhergestellt, die noch keine Daten haben.',
      'Choisissez le fichier zip de la sauvegarde. FluxOS n’écrase rien : les documents vont dans un nouveau dossier « {0} », et les données d’une application ne sont restaurées que si elle n’en a pas encore.'],
    ['Fájl kiválasztása…', 'Choose file…', 'Datei auswählen…', 'Choisir le fichier…'],
    ['A visszaállítás nem sikerült', 'The restore failed', 'Die Wiederherstellung ist fehlgeschlagen', 'La restauration a échoué'],
    ['Ez nem FluxOS-mentés: nincs benne files/ vagy data/ mappa.', 'This is not a FluxOS backup: it has no files/ or data/ folder.', 'Dies ist keine FluxOS-Sicherung: Sie enthält keinen Ordner files/ oder data/.', 'Ce n’est pas une sauvegarde FluxOS : elle ne contient ni dossier files/ ni dossier data/.'],
    ['Letöltések mappa', 'Downloads folder', 'Downloads-Ordner', 'Dossier Téléchargements'],
    ['A böngésző mappaválasztója nyílik meg: válaszd a gép Letöltések mappáját. A FluxOS csak olvassa, nem módosít benne semmit.',
      'The browser’s folder picker opens: choose the computer’s Downloads folder. FluxOS only reads it and changes nothing in it.',
      'Die Ordnerauswahl des Browsers öffnet sich: Wählen Sie den Downloads-Ordner des Computers. FluxOS liest ihn nur und ändert nichts darin.',
      'Le sélecteur de dossier du navigateur s’ouvre : choisissez le dossier Téléchargements de l’ordinateur. FluxOS le lit seulement et n’y modifie rien.'],
    ['A FluxOS újra hozzáférést kér a(z) „{0}” mappához. Csak olvassa, nem módosít benne semmit.',
      'FluxOS asks for access to the folder “{0}” again. It only reads it and changes nothing in it.',
      'FluxOS bittet erneut um Zugriff auf den Ordner „{0}“. Es liest ihn nur und ändert nichts darin.',
      'FluxOS demande à nouveau l’accès au dossier « {0} ». Il le lit seulement et n’y modifie rien.'],
    ['Másik mappa…', 'Another folder…', 'Anderer Ordner…', 'Autre dossier…'],
    ['Kiválasztás…', 'Choose…', 'Auswählen…', 'Choisir…'],
    ['Dokumentumok', 'Documents', 'Dokumente', 'Documents'],
    ['Letöltések', 'Downloads', 'Downloads', 'Téléchargements'],
    ['A(z) „{0}” app fájlokat szeretne kiadni a gépre: letöltésként, vagy megnyitva és nyomtatva a böngészőben.',
      'The app “{0}” would like to pass files to the computer: as downloads, or opened and printed in the browser.',
      'Die App „{0}“ möchte Dateien an den Computer übergeben: als Download oder im Browser geöffnet und gedruckt.',
      'L’application « {0} » souhaite transmettre des fichiers à l’ordinateur : en téléchargement, ou ouverts et imprimés dans le navigateur.'],
    ['A letöltés nem sikerült', 'The download failed', 'Der Download ist fehlgeschlagen', 'Le téléchargement a échoué'],
    ['{0}: {1}', '{0}: {1}', '{0}: {1}', '{0} : {1}'],
    ['A böngésző letiltotta az új lapot', 'The browser blocked the new tab', 'Der Browser hat den neuen Tab blockiert', 'Le navigateur a bloqué le nouvel onglet'],
    ['Kattints ide a megnyitáshoz.', 'Click here to open it.', 'Klicken Sie hier, um ihn zu öffnen.', 'Cliquez ici pour l’ouvrir.'],
    ['Csak olvasható', 'Read-only', 'Schreibgeschützt', 'Lecture seule'],
    ['A változtatások nem kerülnek lemezre.', 'Changes are not saved to disk.', 'Änderungen werden nicht gespeichert.', 'Les modifications ne sont pas enregistrées.'],
    ['Mentés…', 'Saving…', 'Speichern…', 'Enregistrement…'],
    ['Mentve', 'Saved', 'Gespeichert', 'Enregistré'],
    ['Hibás app: {0}', 'Faulty app: {0}', 'Fehlerhafte App: {0}', 'Application défectueuse : {0}'],
    // Desktop groups (the apps' manifest "category").
    ['Iroda', 'Office', 'Büro', 'Bureautique'],
    ['Szervezés', 'Organising', 'Organisation', 'Organisation'],
    ['Fájlok', 'Files', 'Dateien', 'Fichiers'],
    ['Olvasás és média', 'Reading and media', 'Lesen und Medien', 'Lecture et médias'],
    ['Rendszer', 'System', 'System', 'Système'],
    ['Egyéb', 'Other', 'Sonstiges', 'Autres'],
    ['Nincs app az apps/ mappában.', 'There are no apps in the apps/ folder.', 'Im Ordner apps/ gibt es keine Apps.', 'Aucune application dans le dossier apps/.'],
    ['Ez az app nem indítható:\n{0}', 'This app cannot be started:\n{0}', 'Diese App kann nicht gestartet werden:\n{0}', 'Cette application ne peut pas être lancée :\n{0}'],
    ['Nem sikerült betölteni: {0}\n{1}', 'Could not load: {0}\n{1}', 'Konnte nicht geladen werden: {0}\n{1}', 'Chargement impossible : {0}\n{1}'],
    ['Kis méret', 'Minimise', 'Minimieren', 'Réduire'],
    ['Bezárás', 'Close', 'Schließen', 'Fermer'],
    ['A Worker hibával leállt', 'The worker stopped with an error', 'Der Worker wurde mit einem Fehler beendet', 'Le worker s’est arrêté sur une erreur'],
    ['Az app csak mesh módot ismer, de ez a host vagy böngésző nem tudja', 'The app only supports mesh mode, which this host or browser cannot provide', 'Die App unterstützt nur den Mesh-Modus, den dieser Host oder Browser nicht bietet', 'L’application ne prend en charge que le mode mesh, que cet hôte ou ce navigateur ne permet pas'],
    ['Az app leállt.\n\n{0}', 'The app has stopped.\n\n{0}', 'Die App wurde beendet.\n\n{0}', 'L’application s’est arrêtée.\n\n{0}'],
    ['Várok', 'Wait', 'Warten', 'Attendre'],
    ['A(z) „{0}” nem válaszol.', '“{0}” is not responding.', '„{0}“ reagiert nicht.', '« {0} » ne répond pas.'],
    ['{0} — engedély', '{0} — permission', '{0} — Berechtigung', '{0} — autorisation'],
    ['A(z) „{0}” app a FluxOS beállításainak (nyelv, felület mérete) módosítását kéri.',
      'The app “{0}” wants to change the FluxOS settings (language, interface size).',
      'Die App „{0}“ möchte die FluxOS-Einstellungen (Sprache, Größe der Oberfläche) ändern.',
      'L’application « {0} » souhaite modifier les réglages de FluxOS (langue, taille de l’interface).'],
    ['A(z) „{0}” app a dokumentumaid olvasását kéri a files/ mappában.',
      'The app “{0}” wants to read your documents in the files/ folder.',
      'Die App „{0}“ möchte Ihre Dokumente im Ordner files/ lesen.',
      'L’application « {0} » souhaite lire vos documents dans le dossier files/.'],
    ['A(z) „{0}” app a dokumentumaid olvasását és módosítását kéri a files/ mappában.',
      'The app “{0}” wants to read and change your documents in the files/ folder.',
      'Die App „{0}“ möchte Ihre Dokumente im Ordner files/ lesen und ändern.',
      'L’application « {0} » souhaite lire et modifier vos documents dans le dossier files/.'],
    ['A(z) „{0}” app a dokumentumaid kezelését (áthelyezést a lomtárba is) kéri a files/ mappában.',
      'The app “{0}” wants to manage your documents in the files/ folder (including moving them to the bin).',
      'Die App „{0}“ möchte Ihre Dokumente im Ordner files/ verwalten (auch in den Papierkorb verschieben).',
      'L’application « {0} » souhaite gérer vos documents dans le dossier files/ (y compris les mettre à la corbeille).'],
    ['Nem', 'No', 'Nein', 'Non'],
    ['Csak most', 'Just this time', 'Nur dieses Mal', 'Juste cette fois'],
    ['Engedélyezem', 'Allow', 'Erlauben', 'Autoriser'],
    ['Lomtár ürítése', 'Empty bin', 'Papierkorb leeren', 'Vider la corbeille'],
    ['A(z) „{0}” app a lomtár végleges ürítését kéri ({1} elem). Ez nem vonható vissza.',
      'The app “{0}” wants to empty the bin permanently ({1} items). This cannot be undone.',
      'Die App „{0}“ möchte den Papierkorb endgültig leeren ({1} Elemente). Dies kann nicht rückgängig gemacht werden.',
      'L’application « {0} » souhaite vider définitivement la corbeille ({1} éléments). Cette action est irréversible.'],
    ['Mégse', 'Cancel', 'Abbrechen', 'Annuler'],
    ['Végleges törlés', 'Delete permanently', 'Endgültig löschen', 'Supprimer définitivement'],
    ['Megnyitás', 'Open', 'Öffnen', 'Ouvrir'],
    ['Mentés', 'Save', 'Speichern', 'Enregistrer'],
    ['Megnyitás ezzel: {0}', 'Open with: {0}', 'Öffnen mit: {0}', 'Ouvrir avec : {0}'],
    ['Mindig ezzel nyissa meg a .{0} fájlokat', 'Always open .{0} files with this app', '.{0}-Dateien immer mit dieser App öffnen', 'Toujours ouvrir les fichiers .{0} avec cette application'],
    ['Ez a böngésző nem tud mappát írásra megnyitni, ezért csak olvasható módban fut (a változások nem mentődnek). Írható módhoz Chrome, Edge, Chromium vagy más Chromium-alapú böngésző kell (a Brave-ben ez külön kapcsolóval kapcsolható be).',
      'This browser cannot open a folder for writing, so FluxOS runs read-only (changes are not saved). For write access, use Chrome, Edge, Chromium or another Chromium-based browser (in Brave it has to be switched on with a flag).',
      'Dieser Browser kann keinen Ordner zum Schreiben öffnen, daher läuft FluxOS schreibgeschützt (Änderungen werden nicht gespeichert). Für Schreibzugriff ist Chrome, Edge, Chromium oder ein anderer Chromium-basierter Browser nötig (in Brave muss dies über ein Flag eingeschaltet werden).',
      'Ce navigateur ne peut pas ouvrir un dossier en écriture : FluxOS fonctionne donc en lecture seule (les modifications ne sont pas enregistrées). Pour l’écriture, utilisez Chrome, Edge, Chromium ou un autre navigateur basé sur Chromium (dans Brave, il faut l’activer par un flag).'],
    ['Hiba: {0}', 'Error: {0}', 'Fehler: {0}', 'Erreur : {0}'],
    ['Folytatás: {0}', 'Continue: {0}', 'Fortfahren: {0}', 'Reprendre : {0}'],
    ['Nincs engedély a mappához. Nyisd meg újra.', 'No permission for the folder. Please open it again.', 'Keine Berechtigung für den Ordner. Bitte öffnen Sie ihn erneut.', 'Pas d’autorisation pour le dossier. Veuillez le rouvrir.'],
    ['Válaszd ki a FluxOS-mappát (amelyikben ez az {0} van).', 'Choose the FluxOS folder (the one containing this {0}).', 'Wählen Sie den FluxOS-Ordner (den, der diese {0} enthält).', 'Choisissez le dossier FluxOS (celui qui contient ce fichier {0}).'],
    ['Mappa megnyitása', 'Open folder', 'Ordner öffnen', 'Ouvrir le dossier'],
    ['Megnyitás csak olvashatóként', 'Open read-only', 'Schreibgeschützt öffnen', 'Ouvrir en lecture seule'],
    ['Asztal', 'Desktop', 'Schreibtisch', 'Bureau'],
    ['Mentési állapot', 'Save status', 'Speicherstatus', 'État de l’enregistrement'],
    ['Fájlnév', 'File name', 'Dateiname', 'Nom du fichier'],
    ['Új mappa', 'New folder', 'Neuer Ordner', 'Nouveau dossier'],
    ['Az új mappa neve:', 'Name of the new folder:', 'Name des neuen Ordners:', 'Nom du nouveau dossier :'],
    ['Érvénytelen mappanév.', 'Invalid folder name.', 'Ungültiger Ordnername.', 'Nom de dossier non valide.'],
    ['Nem sikerült: {0}', 'Failed: {0}', 'Fehlgeschlagen: {0}', 'Échec : {0}'],
    ['Nem olvasható: {0}', 'Cannot be read: {0}', 'Nicht lesbar: {0}', 'Illisible : {0}'],
    ['Ez a mappa üres.', 'This folder is empty.', 'Dieser Ordner ist leer.', 'Ce dossier est vide.'],
    ['Válassz ki egy fájlt.', 'Select a file.', 'Wählen Sie eine Datei aus.', 'Sélectionnez un fichier.'],
    ['Adj meg egy érvényes fájlnevet.', 'Enter a valid file name.', 'Geben Sie einen gültigen Dateinamen ein.', 'Saisissez un nom de fichier valide.'],
    ['A(z) „{0}” már létezik. Felülírod?', '“{0}” already exists. Replace it?', '„{0}“ existiert bereits. Ersetzen?', '« {0} » existe déjà. Le remplacer ?'],
    ['nem támogatott ABI: {0}', 'unsupported ABI: {0}', 'nicht unterstützte ABI: {0}', 'ABI non prise en charge : {0}'],
    ['érvénytelen id', 'invalid id', 'ungültige ID', 'identifiant non valide'],
    ['érvénytelen entry', 'invalid entry', 'ungültiger Einstiegspunkt (entry)', 'point d’entrée (entry) non valide'],
    ['érvénytelen ikon', 'invalid icon', 'ungültiges Symbol', 'icône non valide'],
    ['ismeretlen engedély: {0}', 'unknown permission: {0}', 'unbekannte Berechtigung: {0}', 'autorisation inconnue : {0}'],
    ['a permissions lista kell legyen', 'permissions must be a list', 'permissions muss eine Liste sein', 'permissions doit être une liste'],
    ['csak olvasható mód', 'read-only mode', 'schreibgeschützter Modus', 'mode lecture seule'],
  ];

  const DICT = { en: new Map(), de: new Map(), fr: new Map() };
  for (const [hu, en, de, fr] of TEXTS) {
    DICT.en.set(hu, en);
    DICT.de.set(hu, de);
    DICT.fr.set(hu, fr);
  }

  /** Before a folder is mounted: the last language used here, else the browser's. */
  function initial() {
    try {
      const s = localStorage.getItem('fluxos.lang');
      if (LANGS.includes(s)) return s;
    } catch { /* storage blocked */ }
    const n = (navigator.language || 'hu').slice(0, 2).toLowerCase();
    return LANGS.includes(n) ? n : 'hu';
  }

  let lang = initial();
  const listeners = [];

  /** The text in the current language; {0}, {1}… are replaced by the arguments. */
  function t(hu, ...args) {
    const s = (DICT[lang] && DICT[lang].get(hu)) || hu;
    return s.replace(/\{(\d+)\}/g, (m, i) => (args[i] !== undefined ? String(args[i]) : m));
  }

  /** An app's name in the current language (manifest "names", else "name"). */
  function appName(m) {
    return (m.names && typeof m.names[lang] === 'string' && m.names[lang]) || m.name || m.id;
  }

  /** Translates the static page: data-i18n (text), data-i18n-title, data-i18n-code (with <code>). */
  function apply(root = document) {
    document.documentElement.lang = lang;
    for (const el of root.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
    for (const el of root.querySelectorAll('[data-i18n-title]')) {
      el.title = t(el.dataset.i18nTitle);
      el.setAttribute('aria-label', el.title);
    }
    for (const el of root.querySelectorAll('[data-i18n-code]')) {
      const [key, code] = [el.dataset.i18nCode, el.dataset.code || ''];
      el.textContent = '';
      const parts = t(key).split('{0}');
      parts.forEach((p, i) => {
        el.append(p);
        if (i < parts.length - 1) {
          const c = document.createElement('code');
          c.textContent = code;
          el.append(c);
        }
      });
    }
  }

  function setLang(l) {
    if (!LANGS.includes(l)) l = 'hu';
    try { localStorage.setItem('fluxos.lang', l); } catch { /* storage blocked */ }
    if (l === lang && document.documentElement.lang === l) return;
    lang = l;
    apply();
    for (const f of listeners) f(lang);
  }

  window.FluxI18n = {
    t, appName, apply, setLang,
    get lang() { return lang; },
    get locale() { return LOCALES[lang]; },
    onChange(f) { listeners.push(f); },
  };
  document.addEventListener('DOMContentLoaded', () => apply());
})();
