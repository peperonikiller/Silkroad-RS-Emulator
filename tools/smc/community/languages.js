"use strict";
// Rows follow the launcher's locale order. Only trusted labels are translated.
// Leave messages, handles, catalog names and input values in their original form.
const roadLanguage=(()=>{
    const keys=["en","tr","de","es","ar"],choice=document.getElementById("language");
    const words=new Map(`Home|Ana sayfa|Startseite|Inicio|الرئيسية
Events|Etkinlikler|Events|Eventos|الفعاليات
Uniques|Özel canavarlar|Uniques|Únicos|الوحوش الفريدة
Unique tracker|Özel canavar takibi|Unique-Tracker|Rastreador de únicos|متتبع الوحوش الفريدة
☰ Menu|☰ Menü|☰ Menü|☰ Menú|☰ القائمة
↻ Refresh|↻ Yenile|↻ Aktualisieren|↻ Actualizar|↻ تحديث
Hunters & Thieves|Avcılar ve Hırsızlar|Jäger & Diebe|Cazadores y ladrones|الصيادون واللصوص
Hunters|Avcılar|Jäger|Cazadores|الصيادون
Thieves|Hırsızlar|Diebe|Ladrones|اللصوص
account|hesap|Konto|cuenta|حساب
accounts|hesap|Konten|cuentas|حسابات
Average job level|Ortalama meslek seviyesi|Ø Berufsstufe|Nivel medio de oficio|متوسط مستوى المهنة
Top job level|En yüksek meslek seviyesi|Höchste Berufsstufe|Nivel máximo de oficio|أعلى مستوى للمهنة
Average level|Ortalama seviye|Ø Stufe|Nivel medio|متوسط المستوى
Highest level|En yüksek seviye|Höchste Stufe|Nivel máximo|أعلى مستوى
Guild members|Lonca üyeleri|Gildenmitglieder|Miembros de gremio|أعضاء النقابات
Uniques alive|Yaşayan özel canavarlar|Lebende Uniques|Únicos vivos|الوحوش الفريدة الحية
Normal quests|Normal görevler|Normale Quests|Misiones normales|المهام العادية
Find a Unique|Özel canavar ara|Unique suchen|Buscar único|البحث عن وحش فريد
All Uniques|Tüm özel canavarlar|Alle Uniques|Todos los únicos|كل الوحوش الفريدة
Alive|Hayatta|Lebendig|Vivo|حي
Respawning|Yeniden doğuyor|Wiederkehr|Reapareciendo|يعاود الظهور
Respawn in|Yeniden doğma süresi|Wiederkehr in|Reaparece en|الظهور بعد
Last kill|Son öldüren|Letzter Sieg|Última baja|آخر من هزمه
No record yet|Henüz kayıt yok|Noch kein Eintrag|Sin registros|لا يوجد سجل بعد
No matching Uniques.|Eşleşen canavar yok.|Keine Treffer.|Sin coincidencias.|لا توجد نتائج.
Due now|Şimdi|Jetzt|Ahora|الآن
Active events|Aktif etkinlikler|Aktive Events|Eventos activos|الفعاليات الجارية
Upcoming events|Yaklaşan etkinlikler|Kommende Events|Próximos eventos|الفعاليات القادمة
Event schedule|Etkinlik takvimi|Eventkalender|Calendario|جدول الفعاليات
Balloon Carnival|Balon Karnavalı|Ballonkarneval|Carnaval de globos|كرنفال البالونات
Balloon giveaway|Balon dağıtımı|Ballonausgabe|Reparto de globos|توزيع البالونات
Open now|Şimdi açık|Jetzt geöffnet|Abierto|مفتوح الآن
Season|Sezon|Saison|Temporada|الموسم
Daily attempts|Günlük deneme|Versuche pro Tag|Intentos diarios|المحاولات اليومية
Rainbow points|Gökkuşağı puanları|Regenbogenpunkte|Puntos arcoíris|نقاط قوس قزح
Server time|Sunucu saati|Serverzeit|Hora del servidor|توقيت الخادم
Claims per hour|Saatlik kota|Ausgaben pro Stunde|Entregas por hora|عدد مرات الاستلام في الساعة
Rubber drop|Kauçuk şansı|Gummichance|Probabilidad de caucho|فرصة سقوط المطاط
Level gap|Seviye farkı|Stufenabstand|Diferencia de nivel|فرق المستوى
Pump chances & prizes|Şişirme şansı ve ödüller|Chancen & Preise|Probabilidades y premios|فرص النفخ والجوائز
Visit Carnival Manager Jooa in Jangan. Summon a balloon in town with your pet dismissed. Pump to advance, or choose Tack to take the current prize. A burst ends the attempt.|Jangan'da Jooa'yı ziyaret et. Evcil hayvanı geri çağırıp şehirde balonu aç. İlerlemek için Pump, ödülü almak için Tack seç. Patlarsa deneme biter.|Besuche Jooa in Jangan. Schicke dein Tier weg und rufe in der Stadt einen Ballon. Pump erhöht die Stufe, Tack holt den Preis. Platzt er, endet der Versuch.|Visita a Jooa en Jangan. Guarda la mascota e invoca el globo en la ciudad. Usa Pump para subir de nivel o Tack para cobrar el premio. Si estalla, termina el intento.|زر جوا في جانغان. اسحب حيوانك واستدع بالونًا في المدينة. اختر Pump للترقية أو Tack لاستلام الجائزة. تنتهي المحاولة إذا انفجر.
During the last ten minutes of each active hour, claim two random balloons once from Jooa. The stock resets hourly.|Her etkin saatin son on dakikasında Jooa'dan bir defa iki rastgele balon al. Stok saat başı yenilenir.|In den letzten zehn Minuten jeder aktiven Stunde gibt Jooa einmal zwei zufällige Ballons aus. Der Vorrat wird stündlich erneuert.|En los últimos diez minutos de cada hora activa, pide una vez dos globos aleatorios a Jooa. Las existencias se renuevan cada hora.|في آخر عشر دقائق من كل ساعة نشطة، استلم بالونين عشوائيين من جوا مرة واحدة. يتجدد المخزون كل ساعة.
Pick up Rubber Pieces by hand from monsters within the level gap. Jooa trades every ten pieces for one Unicorn balloon.|Seviye aralığındaki canavarlardan kauçuk parçalarını elle topla. Jooa her on parçaya bir Unicorn balonu verir.|Sammle Gummiteile von Monstern im Stufenbereich von Hand auf. Jooa tauscht je zehn Teile gegen einen Einhornballon.|Recoge a mano las piezas de caucho de monstruos dentro del rango de nivel. Jooa cambia cada diez por un globo de unicornio.|اجمع قطع المطاط يدويًا من الوحوش ضمن فرق المستوى. تستبدل جوا كل عشر قطع ببالون يونيكورن.
Each attempt counts toward the daily limit, including bursts. Level 6 settles automatically.|Patlamalar dahil her deneme günlük sınıra sayılır. Seviye 6 otomatik tamamlanır.|Auch geplatzte Ballons zählen zum Tageslimit. Stufe 6 endet automatisch.|Cada intento cuenta para el límite diario, aunque estalle. El nivel 6 se cobra automáticamente.|كل محاولة تحسب ضمن الحد اليومي حتى لو انفجر البالون. تحصل على الجائزة تلقائيًا في المستوى السادس.
Display preferences|Görünüm tercihleri|Anzeigeoptionen|Preferencias de pantalla|تفضيلات العرض
Compact discussions|Kompakt tartışmalar|Kompakte Themen|Debates compactos|مناقشات مضغوطة
Reduce motion|Hareketi azalt|Bewegung reduzieren|Reducir movimiento|تقليل الحركة
Larger text|Büyük metin|Größere Schrift|Texto grande|نص أكبر
Saved topics|Kayıtlı konular|Gespeicherte Themen|Temas guardados|المواضيع المحفوظة
Save topic|Konuyu kaydet|Thema speichern|Guardar tema|حفظ الموضوع
Unsave topic|Kaydı kaldır|Thema entfernen|Dejar de guardar|إلغاء الحفظ
Saved only|Yalnız kayıtlılar|Nur gespeicherte|Solo guardados|المحفوظة فقط
Newest first|En yeniler|Neueste zuerst|Más recientes|الأحدث أولاً
Last activity|Son etkinlik|Letzte Aktivität|Última actividad|آخر نشاط
Most replies|En çok yanıt|Meiste Antworten|Más respuestas|الأكثر ردودًا
Unanswered|Yanıtsız|Unbeantwortet|Sin respuesta|بلا ردود
Search forums|Forumlarda ara|Foren durchsuchen|Buscar en foros|البحث في المنتديات
Search|Ara|Suchen|Buscar|بحث
Search titles, posts, replies or authors|Başlık, gönderi, yanıt veya yazar ara|Titel, Beiträge, Antworten oder Autoren|Títulos, mensajes, respuestas o autores|العناوين أو المشاركات أو الردود أو الكتّاب
Search in|Arama alanı|Suchen in|Buscar en|البحث في
All fields|Tüm alanlar|Alle Felder|Todos los campos|كل الحقول
Titles only|Yalnızca başlıklar|Nur Titel|Solo títulos|العناوين فقط
Posts and replies|Gönderiler ve yanıtlar|Beiträge und Antworten|Mensajes y respuestas|المشاركات والردود
Author|Yazar|Autor|Autor|الكاتب
All statuses|Tüm durumlar|Alle Status|Todos los estados|كل الحالات
Search results|Arama sonuçları|Suchergebnisse|Resultados de búsqueda|نتائج البحث
Matching reply ↗|Eşleşen yanıt ↗|Passende Antwort ↗|Respuesta encontrada ↗|الرد المطابق ↗
No matching discussions. Try another search or reset the filters.|Eşleşen konu yok. Aramayı değiştir veya filtreleri sıfırla.|Keine Treffer. Ändere die Suche oder setze die Filter zurück.|No hay temas que coincidan. Cambia la búsqueda o restablece los filtros.|لا توجد مواضيع مطابقة. جرّب بحثًا آخر أو أعد ضبط المرشحات.
What do the statuses mean?|Durumlar ne anlama geliyor?|Was bedeuten die Statusangaben?|¿Qué significan los estados?|ماذا تعني الحالات؟
The report has been submitted and awaits investigation.|Rapor gönderildi ve inceleme bekliyor.|Der Bericht wurde eingereicht und wartet auf Prüfung.|El informe se ha enviado y está pendiente de revisión.|تم إرسال البلاغ وهو بانتظار التحقيق.
The issue is being investigated or a fix is underway.|Sorun inceleniyor veya çözüm üzerinde çalışılıyor.|Das Problem wird untersucht oder behoben.|Se investiga el problema o se está preparando una solución.|يجري التحقيق في المشكلة أو العمل على إصلاحها.
A fix has been implemented. Please retest when the update is available.|Düzeltme yapıldı. Güncelleme geldiğinde tekrar dene.|Eine Korrektur wurde umgesetzt. Bitte nach dem Update erneut testen.|Se ha implementado una solución. Vuelve a probar cuando esté disponible la actualización.|تم تنفيذ الإصلاح. يرجى إعادة الاختبار عند توفر التحديث.
The report has been resolved, duplicated, determined to be intended behavior or otherwise concluded.|Rapor çözüldü, yinelendi, davranışın amaçlandığı belirlendi veya başka bir nedenle kapatıldı.|Der Fall ist gelöst, doppelt gemeldet, beabsichtigt oder anderweitig abgeschlossen.|El informe se ha resuelto, estaba duplicado, se consideró un comportamiento previsto o se cerró por otro motivo.|تم حل البلاغ أو تبين أنه مكرر أو أن السلوك مقصود أو أُغلق لسبب آخر.
Search titles, posts or authors|Başlık, gönderi veya yazar ara|Titel, Beiträge oder Autoren suchen|Buscar títulos, mensajes o autores|ابحث في العناوين أو المنشورات أو الكتّاب
Quote|Alıntıla|Zitieren|Citar|اقتباس
View profile|Profili gör|Profil ansehen|Ver perfil|عرض الملف
Public profile|Herkese açık profil|Öffentliches Profil|Perfil público|الملف العام
Reset|Sıfırla|Zurücksetzen|Restablecer|إعادة ضبط
Saved for this account on this browser.|Bu hesap için bu tarayıcıda kaydedilir.|Für dieses Konto in diesem Browser gespeichert.|Se guarda para esta cuenta en este navegador.|يتم الحفظ لهذا الحساب في هذا المتصفح.
Botting|Bot yönetimi|Botsteuerung|Automatización|الصيد التلقائي
Switch character|Karakter değiştir|Charakter wechseln|Cambiar personaje|تبديل الشخصية
Each wish costs one Cleaner.|Her dilek bir Temizleyici harcar.|Jeder Wunsch kostet einen Reiniger.|Cada deseo cuesta un limpiador.|تحتاج كل أمنية إلى منظف واحد.
How to collect purchases|Satın aldıklarını nasıl alırsın?|Käufe abholen|Cómo recoger tus compras|كيفية استلام المشتريات
Choose a character|Bir karakter seç|Charakter auswählen|Elige un personaje|اختر شخصية
No matching items.|Eşleşen eşya yok.|Keine passenden Gegenstände.|No hay objetos que coincidan.|لا توجد عناصر مطابقة.
CHARACTER CONTROLS|KARAKTER KONTROLLERİ|CHARAKTERSTEUERUNG|CONTROLES DEL PERSONAJE|التحكم بالشخصية
▷ Start hunt|▷ Avı başlat|▷ Jagd starten|▷ Iniciar caza|▷ بدء الصيد
Hunt offline|Çevrimdışı avlan|Offline jagen|Cazar sin conexión|الصيد دون اتصال
■ Stop|■ Durdur|■ Stoppen|■ Parar|■ إيقاف
Training|Antrenman|Training|Entrenamiento|التدريب
Training area|Antrenman alanı|Trainingsgebiet|Zona de entrenamiento|منطقة التدريب
Targets|Hedefler|Ziele|Objetivos|الأهداف
Monster selection|Canavar seçimi|Monsterauswahl|Selección de monstruos|اختيار الوحوش
Skills|Beceriler|Fertigkeiten|Habilidades|المهارات
Combat rotation|Saldırı sırası|Angriffsfolge|Rotación de combate|تسلسل القتال
Loot|Ganimet|Beute|Botín|الغنائم
Item pickup|Eşya toplama|Gegenstände sammeln|Recogida de objetos|التقاط العناصر
Protection|Koruma|Schutz|Protección|الحماية
Activity|Etkinlik|Aktivität|Actividad|النشاط
Save settings|Ayarları kaydet|Einstellungen speichern|Guardar ajustes|حفظ الإعدادات
Undo edits|Geri al|Zurücksetzen|Deshacer cambios|التراجع عن التعديلات
Hunting radius|Av yarıçapı|Jagdradius|Radio de caza|نطاق الصيد
Session limit|Oturum süresi|Zeitlimit|Límite de sesión|مدة الجلسة
Decision interval|Karar aralığı|Entscheidungsintervall|Intervalo de decisión|فترة اتخاذ القرار
Choose targets by|Hedef seçimi|Zielauswahl|Elegir objetivos por|اختيار الأهداف حسب
Nearest to me|Bana en yakın|Mir am nächsten|Más cerca de mí|الأقرب إليّ
Lowest current HP|En düşük HP|Wenigste LP|Menos PV|أقل نقاط صحة
Higher rank first|Önce yüksek rütbe|Höchster Rang zuerst|Mayor rango primero|الرتبة الأعلى أولاً
Nearest to center|Merkeze en yakın|Nächste zur Mitte|Más cerca del centro|الأقرب إلى المركز
Prioritize monsters attacking me|Bana saldıranlara öncelik ver|Eigene Angreifer bevorzugen|Priorizar a mis atacantes|أولوية لمن يهاجمني
Skip monsters fighting others|Başkalarıyla savaşanları atla|Fremde Kämpfe meiden|Evitar combates ajenos|تجاوز من يقاتل غيري
Stop below HP|HP sınırı|LP-Untergrenze|Límite mínimo de PV|حد الصحة الأدنى
Stop below MP|MP sınırı|MP-Untergrenze|Límite mínimo de PM|حد المانا الأدنى
Moderation|Moderasyon|Moderation|Moderación|الإشراف
Archive|Arşiv|Archiv|Archivo|الأرشيف
Trash|Çöp kutusu|Papierkorb|Papelera|سلة المحذوفات
History|Geçmiş|Verlauf|Historial|السجل
Move to trash|Çöpe taşı|In den Papierkorb|Mover a la papelera|نقل إلى سلة المحذوفات
Restore|Geri yükle|Wiederherstellen|Restaurar|استعادة
Return to archive|Arşive geri al|Zurück ins Archiv|Devolver al archivo|إعادة إلى الأرشيف
Pin|Sabitle|Anheften|Fijar|تثبيت
Unpin|Sabitlemeyi kaldır|Loslösen|Desfijar|إلغاء التثبيت
Edit|Düzenle|Bearbeiten|Editar|تعديل
Cancel|İptal|Abbrechen|Cancelar|إلغاء
Save changes|Değişiklikleri kaydet|Änderungen speichern|Guardar cambios|حفظ التغييرات
Topic|Konu|Thema|Tema|موضوع
Reply|Yanıt|Antwort|Respuesta|رد
View discussion|Tartışmayı görüntüle|Diskussion ansehen|Ver discusión|عرض النقاش
View content|İçeriği göster|Inhalt ansehen|Ver contenido|عرض المحتوى
Nothing here yet.|Henüz bir şey yok.|Noch keine Einträge.|Todavía no hay nada.|لا يوجد شيء هنا بعد.
Deletes {0}|Silinme {0}|Löschung am {0}|Se elimina el {0}|الحذف في {0}
Archived {0}|Arşivlendi {0}|Archiviert am {0}|Archivado el {0}|أُرشف في {0}
Edited by staff {0}|Ekip tarafından düzenlendi {0}|Vom Team bearbeitet am {0}|Editado por el equipo el {0}|عدّله المشرفون في {0}
The parent topic is archived.|Ana konu arşivde.|Das Thema ist archiviert.|El tema está archivado.|الموضوع الأصلي مؤرشف.
Archived posts are visible only to admins and kept until restored or moved to trash.|Arşivlenen gönderileri sadece yöneticiler görür. Geri yüklenene veya çöpe taşınana kadar saklanırlar.|Nur Admins sehen archivierte Beiträge. Sie bleiben bis zur Wiederherstellung oder zum Verschieben in den Papierkorb erhalten.|Solo los administradores ven las publicaciones archivadas. Se conservan hasta que se restauren o se muevan a la papelera.|لا يرى المنشورات المؤرشفة إلا المسؤولون. تبقى حتى استعادتها أو نقلها إلى سلة المحذوفات.
Trash is permanently deleted after 72 hours. Restoring an archived post returns it to the archive.|Çöp kutusundaki gönderiler 72 saat sonra kalıcı olarak silinir. Arşivden gelen gönderiler arşive geri yüklenir.|Nach 72 Stunden werden Beiträge endgültig gelöscht. Archivierte Beiträge werden im Archiv wiederhergestellt.|La eliminación es definitiva tras 72 horas. Al restaurar una publicación archivada se devuelve al archivo.|تُحذف العناصر نهائيًا بعد 72 ساعة. تعود المنشورات المؤرشفة إلى الأرشيف عند استعادتها.
Move this topic and all replies to trash? They will be permanently deleted in 72 hours.|Konu ve tüm yanıtlar çöpe taşınsın mı? 72 saat sonra kalıcı olarak silinecekler.|Thema mit allen Antworten in den Papierkorb verschieben? Nach 72 Stunden werden sie endgültig gelöscht.|¿Mover el tema y todas las respuestas a la papelera? Se eliminarán definitivamente en 72 horas.|هل تريد نقل الموضوع وكل الردود إلى سلة المحذوفات؟ ستُحذف نهائيًا بعد 72 ساعة.
Move this reply to trash? It will be permanently deleted in 72 hours.|Yanıt çöpe taşınsın mı? 72 saat sonra kalıcı olarak silinecek.|Antwort in den Papierkorb verschieben? Sie wird nach 72 Stunden endgültig gelöscht.|¿Mover la respuesta a la papelera? Se eliminará definitivamente en 72 horas.|هل تريد نقل الرد إلى سلة المحذوفات؟ سيُحذف نهائيًا بعد 72 ساعة.
Archive this post? Only admins will be able to see it.|Gönderi arşivlensin mi? Sadece yöneticiler görebilir.|Beitrag archivieren? Nur Admins können ihn dann sehen.|¿Archivar la publicación? Solo los administradores podrán verla.|هل تريد أرشفة المنشور؟ لن يراه إلا المسؤولون.
Restore this post?|Gönderi geri yüklensin mi?|Beitrag wiederherstellen?|¿Restaurar esta publicación?|هل تريد استعادة المنشور؟
Apply this moderation action?|Moderasyon işlemi uygulansın mı?|Aktion durchführen?|¿Aplicar esta acción de moderación?|هل تريد تطبيق إجراء الإشراف؟
Administrator required.|Yönetici izni gerekli.|Adminrechte erforderlich.|Se requiere ser administrador.|صلاحيات المسؤول مطلوبة.
This post changed or expired. Refresh and try again.|Gönderi değişti veya süresi doldu. Sayfayı yenile.|Der Beitrag wurde geändert oder ist abgelaufen. Bitte neu laden.|La publicación cambió o caducó. Actualiza la página.|تغيّر المنشور أو انتهت مهلته. حدّث الصفحة وحاول مجددًا.
Post unavailable.|Gönderi bulunamadı.|Beitrag nicht verfügbar.|Publicación no disponible.|المنشور غير متاح.
Restore the topic first.|Önce konuyu geri yükle.|Zuerst das Thema wiederherstellen.|Restaura primero el tema.|استعد الموضوع أولًا.
Forum|Forum|Forum|Foro|المنتدى
Leaderboards|Sıralamalar|Ranglisten|Clasificaciones|الترتيب
Server stats|Sunucu durumu|Serverdaten|Estadísticas|إحصاءات الخادم
Item Mall|Mağaza|Shop|Tienda|المتجر
Launcher only for an existing Global 1.696 installation. RustyRoad and localhost share all five game archives.|Mevcut Global 1.696 kurulumu için yalnızca başlatıcı. RustyRoad ve localhost aynı beş oyun arşivini kullanır.|Nur der Launcher für eine vorhandene Global-1.696-Installation. RustyRoad und localhost verwenden dieselben fünf Spielarchive.|Solo el lanzador para una instalación de Global 1.696. RustyRoad y localhost comparten los cinco archivos de datos.|المشغّل فقط لتثبيت Global 1.696 موجود مسبقًا. يستخدم RustyRoad والخادم المحلي ملفات اللعبة الخمسة نفسها.
Start with a clean install of SilkroadOnlineGlobal_Official_v1_657.exe.|SilkroadOnlineGlobal_Official_v1_657.exe ile temiz bir kurulum yapın.|Installiere das Spiel neu mit SilkroadOnlineGlobal_Official_v1_657.exe.|Empieza con una instalación limpia de SilkroadOnlineGlobal_Official_v1_657.exe.|ابدأ بتثبيت نظيف باستخدام SilkroadOnlineGlobal_Official_v1_657.exe.
Update to Global 1.696 with the original Silkroad.exe and close it. If unavailable, use the full client ZIP above.|Orijinal Silkroad.exe ile Global 1.696 sürümüne güncelleyip kapatın. Bulamazsanız yukarıdaki tam istemciyi indirin.|Aktualisiere mit der Originaldatei Silkroad.exe auf Global 1.696 und schließe sie. Falls diese Version fehlt, lade den vollständigen Client oben herunter.|Actualiza a Global 1.696 con el Silkroad.exe original y ciérralo. Si no está disponible, descarga el cliente completo de arriba.|حدّث إلى Global 1.696 عبر Silkroad.exe الأصلي ثم أغلقه. إذا تعذر ذلك نزّل حزمة اللعبة الكاملة أعلاه.
Rename the updated original Silkroad.exe to RustyRoad-StockLauncher.bak. If you already have this backup, keep it and save the current launcher separately.|Güncellenmiş orijinal Silkroad.exe dosyasının adını RustyRoad-StockLauncher.bak yapın. Bu yedek zaten varsa koruyun ve mevcut başlatıcıyı ayrıca kaydedin.|Benenne die aktualisierte Originaldatei Silkroad.exe in RustyRoad-StockLauncher.bak um. Falls diese Sicherung schon existiert, behalte sie und sichere den aktuellen Launcher separat.|Cambia el nombre del Silkroad.exe original actualizado a RustyRoad-StockLauncher.bak. Si ya tienes esa copia, consérvala y guarda el lanzador actual aparte.|غيّر اسم الملف الأصلي المحدّث من Silkroad.exe إلى RustyRoad-StockLauncher.bak. إذا كانت النسخة الاحتياطية موجودة فاحتفظ بها واحفظ المشغّل الحالي بشكل منفصل.
Extract beside sro_client.exe. Open Silkroad.exe, wait for RustyRoad to update and press Start.|Dosyaları sro_client.exe yanına çıkarın. Silkroad.exe dosyasını açın, RustyRoad güncellemesini bekleyin ve Start düğmesine basın.|Entpacke die Dateien neben sro_client.exe. Öffne Silkroad.exe, warte auf das RustyRoad-Update und klicke auf Start.|Extrae los archivos junto a sro_client.exe. Abre Silkroad.exe, espera a que RustyRoad se actualice y pulsa Start.|استخرج الملفات بجانب sro_client.exe. شغّل Silkroad.exe وانتظر اكتمال تحديث RustyRoad ثم اضغط Start.
Use Start another client for extra windows. Localhost applies to the next window only and shares your graphics settings.|Ek pencereler için Start another client seçeneğini kullanın. Localhost yalnızca bir sonraki pencereye uygulanır ve grafik ayarlarınızı kullanır.|Öffne weitere Fenster über Start another client. Localhost gilt nur für das nächste Fenster und verwendet dieselben Grafikeinstellungen.|Usa Start another client para abrir más ventanas. Localhost solo afecta a la ventana siguiente y comparte los ajustes gráficos.|لفتح نافذة إضافية اضغط Start another client. ينطبق خيار Localhost على النافذة التالية فقط ويستخدم إعدادات الرسومات نفسها.
Unsigned Windows launcher. It updates the files in this folder. Keep a separate original if you play elsewhere.|İmzasız Windows başlatıcısı bu klasördeki dosyaları günceller. Başka yerde de oynuyorsanız orijinali ayrı tutun.|Der unsignierte Windows-Launcher aktualisiert diese Installation. Bewahre das Original getrennt auf, wenn du auch woanders spielst.|El lanzador de Windows sin firma actualiza esta carpeta. Conserva el original aparte si juegas en otros servidores.|مشغّل Windows غير موقّع يحدّث ملفات هذا المجلد. احتفظ بنسخة أصلية منفصلة إذا كنت تلعب في مكان آخر.
Full Windows client with Silkroad.exe and the RustyRoad icon. Extract into a new folder, open Silkroad.exe, let it update and press Start. No separate launcher download needed.|Silkroad.exe ve RustyRoad simgesiyle tam Windows istemcisi. Yeni bir klasöre çıkarın, Silkroad.exe dosyasını açın, güncellemeyi bekleyin ve Start düğmesine basın. Ayrı bir başlatıcı gerekmez.|Vollständiger Windows-Client mit Silkroad.exe und RustyRoad-Symbol. In einen neuen Ordner entpacken, Silkroad.exe öffnen, das Update abwarten und auf Start klicken. Der Launcher ist enthalten.|Cliente completo para Windows con Silkroad.exe y el icono de RustyRoad. Extrae en una carpeta nueva, abre Silkroad.exe, espera a que se actualice y pulsa Start. El lanzador está incluido.|عميل Windows الكامل مع Silkroad.exe وأيقونة RustyRoad. استخرج الملفات في مجلد جديد وشغّل Silkroad.exe وانتظر التحديث ثم اضغط Start. لا حاجة إلى تنزيل المشغّل منفصلًا.
Downloads|İndirmeler|Downloads|Descargas|التنزيلات
Full client|Tam istemci|Vollständiger Client|Cliente completo|العميل الكامل
Existing installations|Mevcut kurulumlar|Bestehende Installationen|Instalaciones existentes|التثبيتات الحالية
Tools and artwork|Araçlar ve görseller|Werkzeuge und Grafiken|Herramientas e ilustraciones|الأدوات والرسومات
What gets flagged?|Neler işaretlenir?|Was wird markiert?|¿Qué se marca para revisión?|ما الذي يتم وضع علامة عليه؟
Language|Dil|Sprache|Idioma|اللغة
Account|Hesap|Konto|Cuenta|الحساب
Sign in|Giriş yap|Anmelden|Iniciar sesión|تسجيل الدخول
Sign out|Çıkış yap|Abmelden|Cerrar sesión|تسجيل الخروج
Join now|Katıl|Registrieren|Únete|انضم الآن
Admin portal|Yönetim paneli|Verwaltung|Administración|لوحة الإدارة
Player help ↗|Oyuncu desteği ↗|Spielerhilfe ↗|Ayuda ↗|مساعدة اللاعبين ↗
Welcome to Rusty|Rusty’ye hoş geldin|Willkommen bei Rusty|Te damos la bienvenida a Rusty|مرحبًا بك في Rusty
Gather your party, escort a caravan across the desert, or take your chances in Pharaoh’s Tomb.|Grubunu kur, çölde bir kervana eşlik et veya Firavun’un Mezarı’nda şansını dene.|Trommle deine Gruppe zusammen, begleite eine Karawane durch die Wüste oder versuche dein Glück im Grab des Pharaos.|Reúne a tu grupo, escolta una caravana por el desierto o prueba suerte en la Tumba del Faraón.|اجمع فريقك ورافق قافلة عبر الصحراء أو جرّب حظك في مقبرة الفرعون.
Create account|Hesap oluştur|Konto erstellen|Crear cuenta|إنشاء حساب
Visit the forum|Foruma git|Zum Forum|Visitar el foro|زيارة المنتدى
Rusty · Game server|Rusty · Oyun sunucusu|Rusty · Spielserver|Rusty · Servidor|Rusty · خادم اللعبة
Players online|Çevrimiçi oyuncular|Spieler online|Jugadores en línea|اللاعبون المتصلون
Characters|Karakterler|Charaktere|Personajes|الشخصيات
Level cap|En yüksek seviye|Maximalstufe|Nivel máximo|أقصى مستوى
Online|Çevrimiçi|Online|En línea|متصل
Offline|Çevrimdışı|Offline|Desconectado|غير متصل
News|Haberler|Neuigkeiten|Noticias|الأخبار
Archive ↗|Arşiv ↗|Archiv ↗|Archivo ↗|الأرشيف ↗
Read more|Devamını oku|Weiterlesen|Leer más|اقرأ المزيد
comments|yorum|Kommentare|comentarios|تعليقات
Latest discussions|Son tartışmalar|Neue Diskussionen|Últimos debates|أحدث النقاشات
All topics ↗|Tüm konular ↗|Alle Themen ↗|Todos los temas ↗|كل المواضيع ↗
Top players|En iyi oyuncular|Beste Spieler|Mejores jugadores|أفضل اللاعبين
Leaderboards ↗|Sıralamalar ↗|Ranglisten ↗|Clasificaciones ↗|الترتيب ↗
No entries yet.|Henüz kayıt yok.|Noch keine Einträge.|Aún no hay entradas.|لا توجد نتائج بعد.
Server updates will appear here.|Sunucu haberleri burada görünecek.|Hier erscheinen Servermeldungen.|Aquí aparecerán las novedades del servidor.|ستظهر تحديثات الخادم هنا.
No discussions here yet.|Henüz konu yok.|Noch keine Diskussionen.|Aún no hay debates.|لا توجد نقاشات بعد.
Community forum|Topluluk forumu|Community-Forum|Foro de la comunidad|منتدى المجتمع
Bug reports|Hata bildirimleri|Fehlerberichte|Informes de errores|تقارير الأخطاء
Report a bug|Hata bildir|Fehler melden|Informar de un error|الإبلاغ عن خطأ
Include the location, steps, expected result and what happened. Reports are public. Leave out private details.|Konumu, adımları, beklenen ve gerçekleşen sonucu yaz. Bildirimler herkese açıktır. Kişisel bilgi ekleme.|Beschreibe Ort, Schritte, erwartetes und tatsächliches Ergebnis. Berichte sind öffentlich. Lass private Angaben weg.|Indica lugar, pasos, resultado esperado y lo ocurrido. Los informes son públicos. Omite los datos privados.|اذكر الموقع والخطوات والنتيجة المتوقعة وما حدث. البلاغات علنية فلا تذكر بيانات خاصة.
New topic|Yeni konu|Neues Thema|Nuevo tema|موضوع جديد
Sign in to post|Yazmak için giriş yap|Zum Schreiben anmelden|Entra para publicar|سجّل الدخول للنشر
All topics|Tüm konular|Alle Themen|Todos los temas|كل المواضيع
General|Genel|Allgemein|General|عام
Party finder|Grup bul|Gruppensuche|Buscar grupo|البحث عن فريق
Marketplace|Pazar|Marktplatz|Mercado|السوق
Help & guides|Yardım ve rehberler|Hilfe und Anleitungen|Ayuda y guías|المساعدة والأدلة
Staff room|Ekip odası|Teambereich|Equipo|قسم المشرفين
Publish news|Haber yayınla|Neuigkeit posten|Publicar noticia|نشر خبر
Open|Açık|Offen|Abierto|مفتوح
In Progress|Devam ediyor|In Bearbeitung|En curso|قيد العمل
Fixed|Düzeltildi|Behoben|Corregido|تم الإصلاح
Locked|Kilitli|Gesperrt|Bloqueado|مقفل
Report status|Bildirim durumu|Fehlerstatus|Estado del informe|حالة البلاغ
Update status|Durumu güncelle|Status aktualisieren|Actualizar estado|تحديث الحالة
Closed|Kapalı|Geschlossen|Cerrado|مغلق
Board|Bölüm|Bereich|Sección|القسم
Topic title|Konu başlığı|Titel|Título|عنوان الموضوع
Message|Mesaj|Nachricht|Mensaje|الرسالة
Publish topic|Konuyu yayınla|Veröffentlichen|Publicar tema|نشر الموضوع
Add reply|Yanıtla|Antworten|Responder|إضافة رد
Sign in to reply|Yanıtlamak için giriş yap|Zum Antworten anmelden|Entra para responder|سجّل الدخول للرد
This discussion is closed.|Bu konu kapalı.|Dieses Thema ist geschlossen.|Este debate está cerrado.|هذا النقاش مغلق.
← Previous|← Önceki|← Zurück|← Anterior|السابق →
Next →|Sonraki →|Weiter →|Siguiente →|← التالي
Server statistics|Sunucu istatistikleri|Serverstatistik|Estadísticas del servidor|إحصاءات الخادم
Rusty · Live status|Rusty · Anlık durum|Rusty · Live-Status|Rusty · En directo|Rusty · الحالة المباشرة
Character levels|Karakter seviyeleri|Charakterstufen|Niveles de personajes|مستويات الشخصيات
Origins|Kökenler|Herkunft|Origen|الأصول
Chinese|Çinli|Chinesisch|China|صيني
European|Avrupalı|Europäisch|Europa|أوروبي
World details|Dünya bilgileri|Weltdaten|Detalles del mundo|تفاصيل العالم
Guilds|Loncalar|Gilden|Gremios|النقابات
Loaded regions|Yüklü bölgeler|Geladene Regionen|Regiones cargadas|المناطق المحمّلة
XP rate|XP oranı|EP-Rate|Tasa de EXP|معدل الخبرة
SP rate|SP oranı|SP-Rate|Tasa de SP|معدل نقاط المهارة
Loot rate|Ganimet oranı|Beuterate|Tasa de botín|معدل الغنائم
Logged out in 7 days|Son 7 günde çıkış yapanlar|Abmeldungen in 7 Tagen|Desconexiones en 7 días|تسجيلات الخروج خلال ٧ أيام
Job levels|Meslek seviyeleri|Berufsstufen|Niveles de oficio|مستويات المهن
Player profile|Oyuncu profili|Spielerprofil|Perfil del jugador|ملف اللاعب
Post history|Gönderi geçmişi|Beitragsverlauf|Publicaciones|سجل المشاركات
No public posts yet.|Henüz herkese açık gönderi yok.|Noch keine öffentlichen Beiträge.|Aún no hay publicaciones públicas.|لا توجد مشاركات عامة بعد.
My characters|Karakterlerim|Meine Charaktere|Mis personajes|شخصياتي
Welcome back|Tekrar hoş geldin|Willkommen zurück|Te damos la bienvenida de nuevo|مرحبًا بعودتك
Email address|E-posta adresi|E-Mail-Adresse|Correo electrónico|البريد الإلكتروني
Password|Şifre|Passwort|Contraseña|كلمة المرور
Current password|Mevcut şifre|Aktuelles Passwort|Contraseña actual|كلمة المرور الحالية
Remember me for 30 days|Beni 30 gün hatırla|30 Tage angemeldet bleiben|Recordarme durante 30 días|تذكرني لمدة ٣٠ يومًا
Forgot password?|Şifreni mi unuttun?|Passwort vergessen?|¿Olvidaste la contraseña?|نسيت كلمة المرور؟
Link an existing game account|Mevcut oyun hesabını bağla|Bestehendes Spielkonto verknüpfen|Vincular una cuenta de juego existente|ربط حساب لعبة موجود
One account. Two ways in.|Tek hesap. İki giriş yolu.|Ein Konto. Zwei Zugänge.|Una cuenta. Dos formas de entrar.|حساب واحد وطريقتان للدخول.
Use your email here and your game login in the client. Both share one password.|Burada e-postanla, oyunda kullanıcı adınla giriş yap. Şifren aynı.|Hier gilt deine E-Mail-Adresse, im Spiel dein Spielname. Das Passwort ist gleich.|Usa tu correo aquí y tu usuario en el juego. La contraseña es la misma.|استخدم بريدك هنا واسم الدخول في اللعبة. كلمة المرور واحدة.
Game login|Oyun kullanıcı adı|Spielkennung|Usuario del juego|اسم الدخول للعبة
Existing game login|Mevcut oyun kullanıcı adı|Bisherige Spielkennung|Usuario actual del juego|اسم الدخول الحالي للعبة
3–16 letters, numbers or underscores.|3–16 harf, rakam veya alt çizgi.|3–16 Buchstaben, Zahlen oder Unterstriche.|3–16 letras, números o guiones bajos.|من ٣ إلى ١٦ حرفًا لاتينيًا أو رقمًا أو شرطة سفلية.
8–32 visible letters, numbers or symbols. No spaces.|8–32 harf, rakam veya simge. Boşluk yok.|8–32 Zeichen ohne Leerzeichen.|8–32 caracteres visibles sin espacios.|من ٨ إلى ٣٢ رمزًا دون مسافات.
Already playing? Link your game account|Zaten oynuyor musun? Hesabını bağla|Spielst du schon? Konto verknüpfen|¿Ya juegas? Vincula tu cuenta|تلعب بالفعل؟ اربط حسابك
Link game account|Oyun hesabını bağla|Spielkonto verknüpfen|Vincular cuenta de juego|ربط حساب اللعبة
Link account|Hesabı bağla|Konto verknüpfen|Vincular cuenta|ربط الحساب
Sign in with email|E-posta ile giriş yap|Mit E-Mail anmelden|Entrar con correo|الدخول بالبريد الإلكتروني
Recover password|Şifre kurtarma|Passwort wiederherstellen|Recuperar contraseña|استعادة كلمة المرور
Send reset link|Sıfırlama bağlantısı gönder|Link senden|Enviar enlace|إرسال رابط الاستعادة
Back to sign in|Girişe dön|Zur Anmeldung|Volver al inicio de sesión|العودة لتسجيل الدخول
Reset password|Şifreyi sıfırla|Passwort zurücksetzen|Restablecer contraseña|إعادة تعيين كلمة المرور
Update both passwords|İki şifreyi de güncelle|Beide Passwörter ändern|Actualizar ambas contraseñas|تحديث كلمتي المرور
Confirm email|E-postayı doğrula|E-Mail bestätigen|Confirmar correo|تأكيد البريد
Manage account|Hesabı yönet|Konto verwalten|Gestionar cuenta|إدارة الحساب
Account settings|Hesap ayarları|Kontoeinstellungen|Ajustes de cuenta|إعدادات الحساب
Change password|Şifreyi değiştir|Passwort ändern|Cambiar contraseña|تغيير كلمة المرور
This changes both logins and signs you out of other browser sessions.|İki giriş şifresi de değişir ve diğer tarayıcı oturumları kapanır.|Ändert beide Zugänge und beendet andere Browsersitzungen.|Cambia ambas contraseñas y cierra otras sesiones.|سيغيّر هذا كلمة مرور الحسابين وينهي جلسات المتصفحات الأخرى.
Email|E-posta|E-Mail|Correo|البريد
Email status|E-posta durumu|E-Mail-Status|Estado del correo|حالة البريد
Confirmed|Doğrulandı|Bestätigt|Confirmado|مؤكد
Unconfirmed|Doğrulanmadı|Unbestätigt|Sin confirmar|غير مؤكد
Delivery off|Gönderim kapalı|Versand aus|Envíos desactivados|الإرسال معطل
Send confirmation|Doğrulama gönder|Bestätigung senden|Enviar confirmación|إرسال التأكيد
Your first character|İlk karakterin|Dein erster Charakter|Tu primer personaje|شخصيتك الأولى
Refresh characters|Karakterleri yenile|Aktualisieren|Actualizar personajes|تحديث الشخصيات
Save profile|Profili kaydet|Profil speichern|Guardar perfil|حفظ الملف
Leaderboard motto|Sıralama sloganı|Ranglistenmotto|Lema|شعار الترتيب
Show on leaderboards|Sıralamada göster|In Ranglisten zeigen|Mostrar en clasificaciones|إظهار في الترتيب
Nothing equipped.|Ekipman yok.|Nichts angelegt.|Sin equipo.|لا توجد معدات.
Your highest-level listed character represents you on the forum. Select a guild name to view its members or manage its icons.|Forumda görünen en yüksek seviyeli karakterin seni temsil eder. Üyeler veya simgeler için lonca adına tıkla.|Dein höchststufiger sichtbarer Charakter vertritt dich im Forum. Wähle eine Gilde für Mitglieder und Symbole.|Tu personaje visible de mayor nivel te representa en el foro. Selecciona un gremio para ver miembros o gestionar iconos.|تمثلك في المنتدى أعلى شخصياتك المدرجة مستوى. اختر النقابة لعرض أعضائها أو إدارة شعاراتها.
Account shop|Hesap mağazası|Kontoshop|Tienda de cuenta|متجر الحساب
Manage Silk|Silk yönetimi|Silk verwalten|Gestionar Silk|إدارة السيلك
Normal Silk|Normal Silk|Normales Silk|Silk normal|سيلك عادي
Premium Silk|Premium Silk|Premium-Silk|Silk prémium|سيلك مميز
Hourly rewards paused|Saatlik ödüller duraklatıldı|Stundenprämien pausiert|Recompensas por hora en pausa|المكافآت الساعية متوقفة
F10 signs you in with your current game character. No website code is needed.|F10 mevcut oyun karakterinle oturum açar. Web sitesi kodu gerekmez.|F10 meldet dich mit deinem aktuellen Spielcharakter an. Du brauchst keinen Code von der Website.|F10 inicia sesión con tu personaje actual. No necesitas un código de la web.|يسجّل F10 دخولك بشخصيتك الحالية في اللعبة. لا تحتاج إلى رمز من الموقع.
Purchases go to your account’s Item Chest in game. Reopen the chest to collect them.|Satın aldıkların oyundaki eşya sandığına gider. Almak için sandığı yeniden aç.|Käufe landen in der Gegenstandstruhe deines Kontos. Öffne sie erneut, um sie abzuholen.|Las compras van al cofre de objetos de tu cuenta. Vuelve a abrirlo para recogerlas.|تصل المشتريات إلى صندوق أغراض حسابك في اللعبة. أعد فتحه لاستلامها.
Browse Normal Silk|Normal Silk ürünleri|Normales Silk durchsuchen|Ver Silk normal|تصفح السيلك العادي
Browse Premium Silk|Premium Silk ürünleri|Premium-Silk durchsuchen|Ver Silk prémium|تصفح السيلك المميز
All categories|Tüm kategoriler|Alle Kategorien|Todas las categorías|كل الفئات
Search within category|Kategoride ara|Kategorie durchsuchen|Buscar en la categoría|بحث في الفئة
Item name or code|Eşya adı veya kodu|Name oder Code|Nombre o código|اسم الغرض أو رمزه
No active offers.|Aktif teklif yok.|Keine aktiven Angebote.|No hay ofertas activas.|لا توجد عروض متاحة.
Download patcher ↓|Yama aracını indir ↓|Patcher herunterladen ↓|Descargar parcheador ↓|تنزيل أداة التحديث ↓
Download ZIP ↓|ZIP indir ↓|ZIP herunterladen ↓|Descargar ZIP ↓|تنزيل ZIP ↓
RustyRoad’s official bot for the iSRO client. Extract the ZIP into its own folder and run RustyRoadBot.exe.|RustyRoad’un iSRO istemcisi için resmi botu. ZIP dosyasını ayrı bir klasöre çıkarın ve RustyRoadBot.exe dosyasını çalıştırın.|RustyRoads offizieller Bot für den iSRO-Client. Entpacke die ZIP-Datei in einen eigenen Ordner und starte RustyRoadBot.exe.|El bot oficial de RustyRoad para el cliente de iSRO. Extrae el ZIP en una carpeta aparte y ejecuta RustyRoadBot.exe.|بوت RustyRoad الرسمي لعميل iSRO. فك ضغط ملف ZIP في مجلد منفصل وشغّل RustyRoadBot.exe.
RustyRoadBot is a fork of|RustyRoadBot’un temel aldığı proje|RustyRoadBot ist ein Fork von|RustyRoadBot es una bifurcación de|RustyRoadBot نسخة متفرعة من
Originally developed by Niklas Gödde (ngoedde) and Mahmut YILDIRIM (SDClowen).|İlk geliştiriciler Niklas Gödde (ngoedde) ve Mahmut YILDIRIM (SDClowen).|Ursprünglich entwickelt von Niklas Gödde (ngoedde) und Mahmut YILDIRIM (SDClowen).|Desarrollado originalmente por Niklas Gödde (ngoedde) y Mahmut YILDIRIM (SDClowen).|طوّر النسخة الأصلية Niklas Gödde (ngoedde) وMahmut YILDIRIM (SDClowen).
The Silkroad Developer Community maintains OasisBot.|OasisBot’un bakımını Silkroad Developer Community üstleniyor.|Die Silkroad Developer Community pflegt OasisBot.|Silkroad Developer Community se encarga del mantenimiento de OasisBot.|يتولى فريق Silkroad Developer Community صيانة OasisBot.
RustyRoadBot source pending|RustyRoadBot kaynak kodu henüz yayımlanmadı|Quellcode für RustyRoadBot noch ausstehend|Código fuente de RustyRoadBot pendiente de publicación|كود RustyRoadBot المصدري بانتظار النشر
Download RustyRoadBot source ↓|RustyRoadBot kaynak kodunu indir ↓|RustyRoadBot-Quellcode herunterladen ↓|Descargar código fuente de RustyRoadBot ↓|تنزيل كود RustyRoadBot المصدري ↓
RustyRoad Press Kit|RustyRoad Basın Kiti|RustyRoad Pressemappe|Kit de prensa de RustyRoad|الحزمة الإعلامية لـ RustyRoad
72 loading screens, ultrawide wallpapers, launcher artwork, icons and the RustyRoad wordmark.|72 yükleme ekranı, ultra geniş duvar kâğıtları, başlatıcı görselleri, simgeler ve RustyRoad logosu.|72 Ladebilder, ultrabreite Hintergrundbilder, Launcher-Grafiken, Symbole und das RustyRoad-Logo.|72 pantallas de carga, fondos panorámicos, ilustraciones, iconos y el logotipo de RustyRoad.|٧٢ شاشة تحميل وخلفيات عريضة ورسومات المشغّل وأيقونات وشعار RustyRoad.
Give the official Global launcher RustyRoad artwork and icons. Connect to RustyRoad or your own server for updates, notices, website links, game login and the F10 Item Mall.|Resmî başlatıcıya RustyRoad görselleri ve simgeleri ekle. Güncellemeler, duyurular, bağlantılar, giriş ve F10 için RustyRoad veya kendi sunucuna bağlan.|Gib dem offiziellen Launcher den RustyRoad-Look. Verbinde ihn für Updates, Meldungen, Links, Login und F10 mit RustyRoad oder deinem Server.|Personaliza el lanzador oficial con el arte de RustyRoad. Conéctalo a RustyRoad o a tu servidor para actualizar, leer avisos, abrir enlaces, entrar y usar F10.|أضف رسومات RustyRoad وأيقوناتها إلى المشغّل الرسمي. اتصل بخادم RustyRoad أو خادمك للتحديثات والإشعارات والروابط والدخول ومتجر F10.
Extract the launcher beside sro_client.exe in your game folder. See START-HERE.txt for setup.|Başlatıcıyı sro_client.exe yanına çıkar. Kurulum için START-HERE.txt dosyasına bak.|Entpacke den Launcher neben sro_client.exe. Hinweise stehen in START-HERE.txt.|Extrae el lanzador junto a sro_client.exe. Consulta START-HERE.txt.|فك ضغط المشغّل بجانب sro_client.exe وراجع START-HERE.txt للإعداد.
Upgrading from 1.2.0?|1.2.0’dan mı yükseltiyorsun?|Update von 1.2.0?|¿Actualizas desde 1.2.0?|تحدّث من 1.2.0؟
This release fixes the “Please Execute the Silkroad.exe” error when you press Start. Replace the old patcher and apply once. You can skip Restore and keep your server address.|Start hatası giderildi. Eski yama aracını değiştirip bir kez uygula. Restore gerekmez. Sunucu adresini koruyabilirsin.|Der Startfehler wurde behoben. Ersetze den Patcher und wende ihn einmal an. Überspringe Restore und behalte die Serveradresse.|Se corrige el error de Start. Sustituye el parcheador y aplícalo una vez. Puedes omitir Restore y conservar el servidor.|أصلحنا خطأ بدء اللعبة. استبدل الأداة وطبّق التحديث مرة واحدة. يمكنك تخطي Restore والاحتفاظ بعنوان خادمك.
Close the game and launcher. Extract the ZIP beside|Oyunu ve başlatıcıyı kapat. ZIP’i şu dosyanın yanına çıkar|Schließe Spiel und Launcher. Entpacke das ZIP neben|Cierra el juego y el lanzador. Extrae el ZIP junto a|أغلق اللعبة والمشغّل وفك الضغط بجانب
, run the patcher and select|, yama aracını açıp şunu seç|, starte den Patcher und wähle|, ejecuta el parcheador y elige|، شغّل الأداة واختر
. For RustyRoad, keep the default settings. Open|. RustyRoad için varsayılan ayarları koru. Şunu aç|. Verwende für RustyRoad die Vorgaben. Öffne|. Para RustyRoad conserva los ajustes predeterminados. Abre|. استخدم الإعدادات الافتراضية لخادم RustyRoad. افتح
to update and play.|ve oyunu güncelle.|zum Aktualisieren und Spielen.|para actualizar y jugar.|للتحديث واللعب.
Keep the backups for Restore. The patcher and patched launcher are unsigned.|Restore için yedekleri sakla. Araç ve güncellenen başlatıcı imzasızdır.|Bewahre die Sicherungen für Restore auf. Patcher und angepasster Launcher sind unsigniert.|Conserva las copias para Restore. El parcheador y el lanzador modificado no tienen firma digital.|احتفظ بالنسخ الاحتياطية لخيار Restore. الأداة والمشغّل المعدّل غير موقّعين رقميًا.
The button below the minimap now opens Bug reports instead of Facebook. External links open in your default browser. Reapply once to upgrade.|Mini haritanın altındaki düğme artık Facebook yerine Hata bildirimleri bölümünü açıyor. Dış bağlantılar varsayılan tarayıcında açılır. Güncellemek için yamayı bir kez daha uygula.|Die Schaltfläche unter der Minikarte öffnet jetzt die Fehlerberichte statt Facebook. Externe Links öffnen sich im Standardbrowser. Wende den Patch zum Aktualisieren erneut an.|El botón bajo el minimapa ahora abre los informes de errores en lugar de Facebook. Los enlaces externos se abren en tu navegador predeterminado. Vuelve a aplicar el parche para actualizar.|يفتح الزر أسفل الخريطة المصغرة الآن قسم بلاغات الأخطاء بدلًا من فيسبوك. تُفتح الروابط الخارجية في متصفحك الافتراضي. أعد تطبيق التصحيح مرة واحدة للتحديث.
Keep the backups for Restore. The patcher is unsigned. Applying it invalidates the publisher signatures on Silkroad.exe and sro_client.exe.|Restore için yedekleri sakla. Yama aracı imzasızdır. Yamayı uygulamak Silkroad.exe ve sro_client.exe dosyalarının yayıncı imzalarını geçersiz kılar.|Bewahre die Sicherungen für Restore auf. Der Patcher ist unsigniert. Der Patch macht die Herstellersignaturen von Silkroad.exe und sro_client.exe ungültig.|Conserva las copias para Restore. El parcheador no tiene firma. Aplicar el parche invalida las firmas del editor de Silkroad.exe y sro_client.exe.|احتفظ بالنسخ الاحتياطية لخيار Restore. الأداة غير موقّعة. يؤدي تطبيق التصحيح إلى إبطال توقيعي الناشر على Silkroad.exe وsro_client.exe.
Admin history|Yönetici geçmişi|Adminverlauf|Historial de administración|سجل الإدارة
Administration|Yönetim|Verwaltung|Administración|الإدارة
GM commands|GM komutları|GM-Befehle|Comandos de GM|أوامر المشرف
Target or details|Hedef veya ayrıntılar|Ziel oder Details|Objetivo o detalles|الهدف أو التفاصيل
Action and result|İşlem ve sonuç|Aktion und Ergebnis|Acción y resultado|الإجراء والنتيجة
GM commands show the account and character. Queued means the game accepted the request. Delivery is not confirmed. Rejected grants, spawns of 10 or more monsters, equipment at +10 or above and grants of 100 or more stat points are also flagged.|GM komutları hesabı ve karakteri gösterir. Queued, oyunun isteği kabul ettiğini belirtir. Teslimat doğrulanmamıştır. Reddedilen tahsisler, 10 veya daha fazla canavar, +10 ve üzeri ekipman ve 100 veya daha fazla özellik puanı da işaretlenir.|GM-Befehle zeigen Konto und Charakter. Queued bedeutet, dass das Spiel die Anfrage angenommen hat. Die Ausführung ist unbestätigt. Abgelehnte Vergaben, mindestens 10 Monster, Ausrüstung ab +10 und mindestens 100 Attributpunkte werden ebenfalls markiert.|Los comandos de GM muestran la cuenta y el personaje. Queued indica que el juego aceptó la solicitud. La entrega no está confirmada. También se marcan las entregas rechazadas, la invocación de 10 monstruos o más, el equipo de +10 o superior y las asignaciones de 100 puntos de atributo o más.|تُظهر أوامر المشرف الحساب والشخصية. تعني Queued أن اللعبة قبلت الطلب ولم تؤكد التنفيذ بعد. تُميّز أيضًا المنح المرفوضة واستدعاء 10 وحوش أو أكثر والمعدات من +10 فما فوق ومنح 100 نقطة سمة أو أكثر.
All activity|Tüm işlemler|Alle Aktivitäten|Toda la actividad|كل الأنشطة
Flagged changes|İşaretli değişiklikler|Markierte Änderungen|Cambios marcados|التغييرات المحددة
Review changes of 10 million gold, 10,000 SP, 10 levels, 100 items or 1,000 Silk and above. Every hourly rate change is flagged.|10 milyon altın, 10.000 SP, 10 seviye, 100 eşya, 1.000 Silk ve üzeri değişiklikler ile her saatlik oran değişikliğini incele.|Prüfe Änderungen ab 10 Mio. Gold, 10.000 SP, 10 Stufen, 100 Gegenständen oder 1.000 Silk sowie jede Änderung des Stundensatzes.|Revisa los cambios de al menos 10 millones de oro, 10.000 SP, 10 niveles, 100 objetos o 1.000 Silk y todos los cambios de la tarifa por hora.|راجع التغييرات من ١٠ ملايين ذهب أو ١٠ آلاف نقطة مهارة أو ١٠ مستويات أو ١٠٠ غرض أو ١٠٠٠ سيلك فأكثر وكل تغيير للمعدل الساعي.
Older character receipts may have no recorded operator. Times are local.|Eski işlemlerde yönetici kaydı olmayabilir. Saatler yereldir.|Bei älteren Belegen kann der Bearbeiter fehlen. Ortszeit.|Los cambios antiguos pueden carecer de operador. Horas locales.|قد لا يظهر اسم المسؤول للسجلات القديمة. الوقت محلي.
Time|Zaman|Zeit|Hora|الوقت
Operator|Yönetici|Bearbeiter|Responsable|المسؤول
Target|Hedef|Ziel|Destino|الهدف
Change|Değişiklik|Änderung|Cambio|التغيير
Review|İncele|Prüfen|Revisar|مراجعة
Not recorded|Kayıt yok|Nicht erfasst|Sin registrar|غير مسجل
Gold|Altın|Gold|Oro|الذهب
Skill points|Beceri puanları|Fertigkeitspunkte|Puntos de habilidad|نقاط المهارة
Level|Seviye|Stufe|Nivel|المستوى
Character|Karakter|Charakter|Personaje|شخصية
Hourly Silk rate|Saatlik Silk oranı|Silk pro Stunde|Silk por hora|السيلك في الساعة
Previous|Önceki|Zurück|Anterior|السابق
Next|Sonraki|Weiter|Siguiente|التالي
No activity yet.|Henüz işlem yok.|Noch keine Aktivität.|Aún no hay actividad.|لا يوجد نشاط بعد.
Return home|Ana sayfaya dön|Zur Startseite|Volver al inicio|العودة للرئيسية
Couldn’t open this page|Bu sayfa açılamadı|Seite nicht verfügbar|No se pudo abrir esta página|تعذر فتح الصفحة
Launcher notices|Başlatıcı duyuruları|Launcher-Meldungen|Avisos del lanzador|إعلانات المشغّل
Launcher image|Başlatıcı görseli|Launcher-Bild|Imagen del lanzador|صورة المشغّل
Save launcher image|Görseli kaydet|Bild speichern|Guardar imagen|حفظ الصورة
Preview panel|Önizleme|Vorschau|Vista previa|معاينة
New notice|Yeni duyuru|Neue Meldung|Nuevo aviso|إعلان جديد
Title|Başlık|Titel|Título|العنوان
Notices|Duyurular|Meldungen|Avisos|الإعلانات
Delete|Sil|Löschen|Eliminar|حذف
Exact character name|Tam karakter adı|Exakter Charaktername|Nombre exacto|اسم الشخصية بالضبط
Currency|Para birimi|Währung|Moneda|العملة
Amount|Miktar|Menge|Cantidad|الكمية
Review grant|İşlemi incele|Gutschrift prüfen|Revisar entrega|مراجعة المنحة
Online rewards|Çevrimiçi ödüller|Online-Prämien|Recompensas en línea|مكافآت الاتصال
Premium Silk per hour|Saatlik Premium Silk|Premium-Silk pro Stunde|Silk prémium por hora|سيلك مميز في الساعة
Save hourly rate|Saatlik oranı kaydet|Stundensatz speichern|Guardar tarifa|حفظ المعدل
Members|Üyeler|Mitglieder|Miembros|الأعضاء
Union|İttifak|Union|Unión|الاتحاد
Strength|Güç|Stärke|Fuerza|القوة
Intelligence|Zekâ|Intelligenz|Inteligencia|الذكاء
Stat points|Stat puanları|Attributpunkte|Puntos de atributo|نقاط السمات
Experience|Deneyim|Erfahrung|Experiencia|الخبرة
Bag slots used|Dolu çanta yuvaları|Belegte Plätze|Espacios ocupados|الخانات المستخدمة
Pets|Evcil hayvanlar|Begleiter|Mascotas|الحيوانات الأليفة
Optional public message|İsteğe bağlı herkese açık mesaj|Öffentliche Nachricht (optional)|Mensaje público opcional|رسالة عامة اختيارية
Coming soon|Yakında|Demnächst|Próximamente|قريبًا
Opening RustyRoad…|RustyRoad açılıyor…|RustyRoad lädt…|Abriendo RustyRoad…|جارٍ فتح RustyRoad…
Sign in to Rusty with|Rusty’ye şu hesapla gir|Melde dich bei Rusty an als|Entra en Rusty con|سجّل الدخول إلى Rusty باستخدام
and create a character. Come back here after saving to manage its profile.|ve karakter oluştur. Kaydettikten sonra profili buradan yönet.|und erstelle einen Charakter. Nach dem Speichern kannst du hier sein Profil verwalten.|y crea un personaje. Vuelve aquí al guardar para gestionar su perfil.|وأنشئ شخصية. عد بعد الحفظ لإدارة ملفها.
Confirm your email to enable recovery.|Kurtarma için e-postanı doğrula.|Bestätige deine E-Mail für die Kontowiederherstellung.|Confirma tu correo para recuperar tu cuenta.|أكّد بريدك لتفعيل الاستعادة.
Lock|Kilitle|Sperren|Cerrar|إغلاق
Unlock|Kilidi aç|Entsperren|Abrir|فتح
Hide topic|Konuyu gizle|Thema verbergen|Ocultar tema|إخفاء الموضوع
Hide reply|Yanıtı gizle|Antwort verbergen|Ocultar respuesta|إخفاء الرد
reply|yanıt|Antwort|respuesta|رد
replies|yanıt|Antworten|respuestas|ردود
Normal Silk / hour|Normal Silk / saat|Normales Silk / Stunde|Silk normal / hora|سيلك عادي في الساعة
Silk per hour|Saatlik Silk|Silk pro Stunde|Silk por hora|سيلك في الساعة
Premium Silk / hour|Premium Silk / saat|Premium-Silk / Stunde|Silk prémium / hora|سيلك مميز في الساعة
of 60 minutes|/ 60 dakika|von 60 Minuten|de 60 minutos|من ٦٠ دقيقة
Spend {0} on {1} for {2}?|{2} için {1} ürününe {0} harcansın mı?|Für {2} den Artikel {1} für {0} kaufen?|¿Gastar {0} en {1} para {2}?|هل تريد إنفاق {0} على {1} لحساب {2}؟
Purchased. Open the Item Chest in game.|Satın alındı. Oyunda eşya sandığını aç.|Gekauft. Öffne die Gegenstandstruhe im Spiel.|Compra realizada. Abre el cofre de objetos del juego.|تم الشراء. افتح صندوق الأغراض في اللعبة.
Insufficient Silk.|Yetersiz Silk.|Nicht genug Silk.|Silk insuficiente.|رصيد السيلك غير كافٍ.
Check your sign-in details.|Giriş bilgilerini kontrol et.|Prüfe deine Anmeldedaten.|Comprueba tus datos de acceso.|تحقق من بيانات الدخول.
Please slow down and try again later.|Biraz bekleyip tekrar dene.|Bitte warte und versuche es später erneut.|Espera e inténtalo más tarde.|انتظر قليلًا وحاول مرة أخرى.
Changes saved.|Değişiklikler kaydedildi.|Änderungen gespeichert.|Cambios guardados.|تم حفظ التغييرات.
Reply posted.|Yanıt yayınlandı.|Antwort gesendet.|Respuesta publicada.|نُشر الرد.
Email confirmed.|E-posta doğrulandı.|E-Mail bestätigt.|Correo confirmado.|تم تأكيد البريد.
Password updated. Sign in again.|Şifre güncellendi. Tekrar giriş yap.|Passwort geändert. Melde dich erneut an.|Contraseña actualizada. Vuelve a entrar.|تم تحديث كلمة المرور. سجّل الدخول مجددًا.
If this email is confirmed, a reset link will arrive shortly.|E-postan doğrulanmışsa sıfırlama bağlantısı yakında gelecek.|Bei bestätigter E-Mail erhältst du gleich einen Link.|Si el correo está confirmado, recibirás un enlace en breve.|إذا كان بريدك مؤكدًا فسيصلك رابط الاستعادة قريبًا.
Accounts earn Premium Silk every 60 minutes in the world. Progress carries across logins. Set zero to pause.|Oyunda her 60 dakikada Premium Silk kazanılır. Süre sonraki oturuma aktarılır. Durdurmak için sıfır gir.|Konten erhalten alle 60 Minuten im Spiel Premium-Silk. Der Fortschritt bleibt erhalten. Mit 0 pausieren.|Las cuentas ganan Silk prémium cada 60 minutos de juego. El progreso se conserva entre sesiones. Usa cero para pausar.|تكسب الحسابات سيلك مميزًا كل ٦٠ دقيقة في اللعبة. يُحفظ التقدم بين الجلسات. ضع صفرًا للإيقاف.
Silk management|Silk yönetimi|Silk-Verwaltung|Gestión de Silk|إدارة السيلك
Silk settings saved.|Silk ayarları kaydedildi.|Silk-Einstellungen gespeichert.|Ajustes de Silk guardados.|تم حفظ إعدادات السيلك.`.split("\n").map(row=>{
        const fields=row.split("|");
        return [fields[0],fields];
    }));
    const original=new WeakMap();
    let locale="en";
    try {locale=localStorage.getItem("rr-language")||locale}catch{}
    if(!keys.includes(locale))locale="en";
    function t(value){
        const word=String(value).trim();
        const label=words.get(word)?.[keys.indexOf(locale)];
        return label?String(value).replace(word,()=>label):value;
    }
    function apply(root){
        if(!root||locale==="en")return;
        const walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
        while(walker.nextNode()){
            const node=walker.currentNode;
            if(!node.data.trim()||node.parentElement.closest("script,style,noscript,textarea,code,bdi,.post,.prose,.guild,.byline,.character h2,[data-product] :is(h2,small),[translate=no],a[href^='#player/'],a[href^='#guild/'],.grow a[href^='#topic/'],#language"))continue;
            const source=original.get(node)??node.data;
            original.set(node,source);
            const translated=t(source);
            if(translated!==node.data)node.data=translated;
        }
        for(const field of root.querySelectorAll("[placeholder]"))field.placeholder=t(field.placeholder);
    }
    document.documentElement.lang=locale;
    document.documentElement.dir=locale==="ar"?"rtl":"ltr";
    choice.value=locale;
    choice.setAttribute("aria-label",t("Language"));
    choice.addEventListener("change",()=>{
        try{localStorage.setItem("rr-language",choice.value)}catch{
            document.documentElement.lang=locale=choice.value;
            document.documentElement.dir=locale==="ar"?"rtl":"ltr";
            apply(document.body);
            return;
        }
        location.reload();
    });
    apply(document.body);
    return {t,apply,locale};
})();
