"""Puts the Age of ORN trailer's own subtitles, in every wallet language, where
the Market keeps subtitles. Its worker then sends them to Bunny by itself.
  look:   python3 trailer.py
  apply:  python3 trailer.py --apply <video guid>"""
import json, os, sqlite3, sys, time

DB = os.environ.get("TRAILER_DB", "/var/lib/orien-market/market.db")
TIMES = [
    (3.858, 5.804), (6.430, 8.376), (9.430, 11.166), (11.216, 13.948), (15.431, 17.096), (17.146, 18.810),
    (18.860, 20.525), (20.575, 22.521), (24.004, 26.807), (30.005, 32.379), (42.007, 44.381), (49.215, 50.151),
    (50.201, 52.244), (52.294, 54.669), (63.824, 68.385), (71.433, 73.529),
]
WORDS = {
"en": """A thousand years ago,
they borrowed light from tomorrow.
Now tomorrow wants it back.
Pip: This wasn’t supposed to happen yet.
hORNet: The quick one
Strawberry: The strong one
Rabbit: The restless one
VanguORN: The proud one
UnicORN: The kind one
Thistlewick: The Forest Guardian
? ? ?
Admiral Clatter: THE TIDE IS LATE!
I SHALL HAVE WORDS WITH THE TIDE!
Admiral Clatter: Flag Officer of the Falls
Age of ORN: The Hollow Mountain · Coming soon
Strawberry: I punched a sad crystal.""",
"es": """Hace mil años,
tomaron prestada la luz del mañana.
Ahora el mañana la reclama.
Pip: Esto no tenía que pasar todavía.
hORNet: Pura velocidad
Strawberry: Pura fuerza
Rabbit: Puro nervio
VanguORN: Puro orgullo
UnicORN: Pura bondad
Thistlewick: Guardián del Bosque
¿ ? ?
Almirante Clatter: ¡LA MAREA LLEGA TARDE!
¡TENDRÉ UNAS PALABRAS CON LA MAREA!
Almirante Clatter: Comandante de la Flota de las Cascadas
Age of ORN: La Montaña Hueca · Próximamente
Strawberry: Le di un puñetazo a un cristal triste.""".replace("¿ ? ?", "? ? ?"),
"zh": """一千年前，
他们向明天借来了光。
如今，明天要把它讨回去。
Pip：这事本不该现在就发生。
hORNet：动作最快
Strawberry：力气最大
Rabbit：最闲不住
VanguORN：最骄傲
UnicORN：最善良
Thistlewick：森林守护者
？？？
Clatter 上将：潮水迟到了！
我要找潮水好好理论理论！
Clatter 上将：瀑布舰队司令
Age of ORN：空心山 · 即将推出
Strawberry：我揍了一块伤心的水晶。""",
"zh-TW": """一千年前，
他們向明天借來了光。
如今，明天要把它討回去。
Pip：這件事本來不該現在就發生。
hORNet：動作最快
Strawberry：力氣最大
Rabbit：最閒不住
VanguORN：最驕傲
UnicORN：最善良
Thistlewick：森林守護者
？？？
Clatter 上將：潮水遲到了！
我要找潮水好好理論理論！
Clatter 上將：瀑布艦隊司令
Age of ORN：空心山 · 即將推出
Strawberry：我揍了一塊傷心的水晶。""",
"ja": """千年前、
彼らは明日から光を借りた。
今、明日がそれを取り返しに来る。
Pip：まだ起こるはずじゃなかったのに。
hORNet：すばやい子
Strawberry：力持ちの子
Rabbit：じっとしていられない子
VanguORN：誇り高い子
UnicORN：やさしい子
Thistlewick：森の守護者
？？？
Clatter提督：潮が遅刻しておる！
潮にひとこと言ってやらねばならん！
Clatter提督：大滝艦隊の司令官
Age of ORN：空洞の山 · 近日公開
Strawberry：悲しそうなクリスタルを殴っちゃった。""",
"ko": """천 년 전,
그들은 내일에게서 빛을 빌렸다.
이제 내일이 그 빛을 돌려받으려 한다.
Pip: 아직 일어날 일이 아니었는데.
hORNet: 날쌘 녀석
Strawberry: 힘센 녀석
Rabbit: 가만있지 못하는 녀석
VanguORN: 자존심 강한 녀석
UnicORN: 다정한 녀석
Thistlewick: 숲의 수호자
? ? ?
Clatter 제독: 밀물이 늦는군!
내 밀물에게 단단히 한마디 해야겠어!
Clatter 제독: 폭포 함대 사령관
Age of ORN: 텅 빈 산 · 출시 예정
Strawberry: 슬픈 수정에 주먹을 날렸어.""",
"pt": """Há mil anos,
pegaram emprestada a luz do amanhã.
Agora o amanhã a quer de volta.
Pip: Isto ainda não era para acontecer.
hORNet: Pura velocidade
Strawberry: Pura força
Rabbit: Pura agitação
VanguORN: Puro orgulho
UnicORN: Pura bondade
Thistlewick: Guardião da Floresta
? ? ?
Almirante Clatter: A MARÉ ESTÁ ATRASADA!
VOU TER UMA CONVA SÉRIA COM A MARÉ!
Almirante Clatter: Comandante da Frota das Cataratas
Age of ORN: A Montanha Oca · Em breve
Strawberry: Dei um soco num cristal triste.""".replace("CONVA ", "CONVERSA "),
"fr": """Il y a mille ans,
ils ont emprunté sa lumière à demain.
Aujourd’hui, demain veut la récupérer.
Pip : Ça ne devait pas arriver si tôt.
hORNet : Tout en vitesse
Strawberry : Tout en force
Rabbit : Toujours en mouvement
VanguORN : Tout en fierté
UnicORN : Tout en bonté
Thistlewick : Gardien de la forêt
? ? ?
Amiral Clatter : LA MARÉE EST EN RETARD !
JE VAIS DIRE DEUX MOTS À LA MARÉE !
Amiral Clatter : Commandant de la flotte des Chutes
Age of ORN : La Montagne creuse · Bientôt disponible
Strawberry : J’ai mis un coup de poing à un cristal triste.""",
"de": """Vor tausend Jahren
liehen sie sich Licht vom Morgen.
Jetzt will das Morgen es zurück.
Pip: Das sollte doch noch gar nicht passieren.
hORNet: Blitzschnell
Strawberry: Bärenstark
Rabbit: Rastlos
VanguORN: Stolz
UnicORN: Herzensgut
Thistlewick: Hüter des Waldes
? ? ?
Admiral Clatter: DIE FLUT IST ZU SPÄT!
MIT DER FLUT HABE ICH EIN WÖRTCHEN ZU REDEN!
Admiral Clatter: Flottenkommandant der Wasserfälle
Age of ORN: Der hohle Berg · Demnächst
Strawberry: Ich hab einen traurigen Kristall gehauen.""",
"id": """Seribu tahun yang lalu,
mereka meminjam cahaya dari hari esok.
Kini hari esok memintanya kembali.
Pip: Ini seharusnya belum terjadi.
hORNet: Si cepat
Strawberry: Si kuat
Rabbit: Si tak bisa diam
VanguORN: Si penuh harga diri
UnicORN: Si baik hati
Thistlewick: Penjaga Hutan
? ? ?
Laksamana Clatter: AIR PASANG TERLAMBAT!
AKU HARUS BICARA DENGAN AIR PASANG ITU!
Laksamana Clatter: Panglima Armada Air Terjun
Age of ORN: Gunung Berongga · Segera hadir
Strawberry: Aku meninju kristal yang sedih.""",
"tr": """Bin yıl önce,
yarından ışık ödünç aldılar.
Şimdi yarın onu geri istiyor.
Pip: Bunun daha olmaması gerekiyordu.
hORNet: Hızlı olan
Strawberry: Güçlü olan
Rabbit: Yerinde duramayan
VanguORN: Gururlu olan
UnicORN: İyi kalpli olan
Thistlewick: Ormanın Koruyucusu
? ? ?
Amiral Clatter: GELGİT GECİKTİ!
GELGİTLE BİR ÇİFT LAFIM OLACAK!
Amiral Clatter: Şelale Filosunun Komutanı
Age of ORN: Oyuk Dağ · Yakında
Strawberry: Üzgün bir kristale yumruk attım.""",
"hi": """हज़ार साल पहले,
उन्होंने आने वाले कल से रोशनी उधार ली।
अब आने वाला कल उसे वापस चाहता है।
Pip: यह अभी नहीं होना चाहिए था।
hORNet: सबसे तेज़
Strawberry: सबसे ताकतवर
Rabbit: सबसे बेचैन
VanguORN: सबसे स्वाभिमानी
UnicORN: सबसे दयालु
Thistlewick: जंगल के रक्षक
? ? ?
एडमिरल Clatter: ज्वार को देर हो गई है!
मुझे इस ज्वार से दो टूक बात करनी होगी!
एडमिरल Clatter: झरनों के बेड़े के कमांडर
Age of ORN: खोखला पहाड़ · जल्द आ रहा है
Strawberry: मैंने एक उदास क्रिस्टल को मुक्का मारा।""",
"vi": """Một nghìn năm trước,
họ đã mượn ánh sáng từ ngày mai.
Giờ đây ngày mai muốn đòi lại.
Pip: Chuyện này đáng lẽ chưa xảy ra.
hORNet: Nhanh nhẹn
Strawberry: Mạnh mẽ
Rabbit: Không chịu ngồi yên
VanguORN: Kiêu hãnh
UnicORN: Nhân hậu
Thistlewick: Người bảo vệ khu rừng
? ? ?
Đô đốc Clatter: THỦY TRIỀU ĐẾN MUỘN!
TA PHẢI NÓI CHUYỆN PHẢI TRÁI VỚI THỦY TRIỀU!
Đô đốc Clatter: Tư lệnh Hạm đội Thác nước
Age of ORN: Ngọn núi rỗng · Sắp ra mắt
Strawberry: Tớ đã đấm một viên pha lê buồn.""",
"ru": """Тысячу лет назад
они взяли свет взаймы у завтрашнего дня.
Теперь завтрашний день требует его назад.
Pip: Этого ещё не должно было случиться.
hORNet: Сама скорость
Strawberry: Сама сила
Rabbit: Вечное движение
VanguORN: Сама гордость
UnicORN: Сама доброта
Thistlewick: Хранитель леса
? ? ?
Адмирал Clatter: ПРИЛИВ ОПАЗДЫВАЕТ!
Я ЕЩЁ ПОГОВОРЮ С ЭТИМ ПРИЛИВОМ!
Адмирал Clatter: Командующий флотом водопадов
Age of ORN: Полая гора · Скоро
Strawberry: Грустный кристалл получил от меня кулаком.""",
"nl": """Duizend jaar geleden
leenden ze licht van morgen.
Nu wil morgen het terug.
Pip: Dit had nog niet mogen gebeuren.
hORNet: De snelle
Strawberry: De sterke
Rabbit: De rusteloze
VanguORN: De trotse
UnicORN: De zachtaardige
Thistlewick: Hoeder van het Woud
? ? ?
Admiraal Clatter: HET TIJ IS TE LAAT!
IK MOET EENS EEN HARTIG WOORDJE MET HET TIJ SPREKEN!
Admiraal Clatter: Vlootcommandant van de Watervallen
Age of ORN: De Holle Berg · Binnenkort
Strawberry: Ik heb een verdrietig kristal gestompt.""",
}
MADE = {lang: [[a, b, text] for (a, b), text in zip(TIMES, words.split("\n"), strict=True)] for lang, words in WORDS.items()}
assert len(MADE) == 15

if __name__ == "__main__":
    apply = len(sys.argv) == 3 and sys.argv[1] == "--apply"
    assert apply or len(sys.argv) == 1, "unknown arguments"
    db = sqlite3.connect(DB if apply else f"file:{DB}?mode=ro", uri=not apply, timeout=20, isolation_level=None)
    db.row_factory = sqlite3.Row
    cols = "id,guid,owner,title,created,state,seconds,language,language_sure,spoken,captions,caption_run,caption_tries,caption_after"
    def show():
        for v in db.execute(f"SELECT {cols} FROM tube_video WHERE state!='removed' ORDER BY id DESC LIMIT 8"):
            made = [tuple(r) for r in db.execute("SELECT lang,sent FROM tube_captions WHERE video=?", [v["id"]])]
            print(json.dumps({**dict(v), "made": made}, ensure_ascii=False))
    if not apply:
        print("triggers:", [r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='trigger' AND tbl_name IN ('tube_video','tube_captions')")])
        show()
        sys.exit()
    guid = sys.argv[2]
    db.execute("PRAGMA foreign_keys=ON")
    db.execute("BEGIN IMMEDIATE")
    v = db.execute(f"SELECT {cols} FROM tube_video WHERE guid=?", [guid]).fetchone()
    assert v and v["state"] == "ready", "no such finished video"
    assert 73 <= (v["seconds"] or 0) <= 100, f"not the trailer's length: {v['seconds']}"
    assert time.time() - v["created"] < 6 * 3600, "not the one uploaded today"
    old = [tuple(r) for r in db.execute("SELECT lang,lines,sent FROM tube_captions WHERE video=?", [v["id"]])]
    # Something already sent would sit in Bunny's network for a month under that name.
    assert not any(sent for _, _, sent in old), "subtitles were already sent for this video"
    print("before:", json.dumps({**dict(v), "old": old}, ensure_ascii=False))
    db.execute("DELETE FROM tube_captions WHERE video=?", [v["id"]])
    db.executemany("INSERT INTO tube_captions(video,lang,lines,sent) VALUES(?,?,?,0)",
                   [(v["id"], lang, json.dumps(lines, ensure_ascii=False)) for lang, lines in MADE.items()])
    db.execute("UPDATE tube_video SET language='en',language_sure=1,spoken='en',captions=NULL,caption_tries=0,caption_after=0 WHERE id=?", [v["id"]])
    db.execute("COMMIT")
    for _ in range(12):
        time.sleep(10)
        done, sent = db.execute("SELECT captions,(SELECT count(*) FROM tube_captions WHERE video=tube_video.id AND sent=1) FROM tube_video WHERE id=?", [v["id"]]).fetchone()
        print("sent", sent, "of 15, state", done, flush=True)
        if done:
            break
