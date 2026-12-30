package md.vibecodium.mobile

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.ConcurrentHashMap

class SyncEngineTest {
    private class FakeRepository(
        val files: MutableMap<String, ByteArray> = ConcurrentHashMap(),
        val modified: MutableMap<String, Long> = ConcurrentHashMap(),
    ) : VaultRepository {
        override val name: String = "vault"
        override val isScoped: Boolean = false

        override suspend fun listNotes(): List<NoteItem> = files.keys.map { noteItem(it, it) }
        override suspend fun readNote(path: String): String =
            files[path]?.toString(Charsets.UTF_8) ?: error("missing $path")

        override suspend fun writeNote(path: String, text: String) = writeBytes(path, text.toByteArray())
        override suspend fun createNote(path: String, text: String): NoteItem {
            writeBytes(path, text.toByteArray())
            return noteItem(path, path)
        }

        override suspend fun deleteNote(path: String) = deleteFile(path)
        override suspend fun createFolder(path: String) = Unit
        override suspend fun renameNote(oldPath: String, newPath: String): NoteItem {
            val bytes = files.remove(oldPath) ?: error("missing $oldPath")
            files[newPath] = bytes
            return noteItem(newPath, newPath)
        }

        override suspend fun renameFolder(oldPath: String, newPath: String) = Unit
        override suspend fun moveEntry(oldPath: String, newPath: String, isFolder: Boolean) = Unit
        override suspend fun copyEntry(oldPath: String, newPath: String, isFolder: Boolean) = Unit
        override suspend fun deleteEntry(path: String, isFolder: Boolean) = Unit

        override suspend fun search(query: String, limit: Int): List<SearchFileResult> = emptyList()

        override suspend fun readAttachment(target: String, notePath: String): ByteArray? = files[target]

        override suspend fun listFiles(): List<VaultFile> =
            files.map { (path, bytes) ->
                VaultFile(path, bytes.size.toLong(), modified[path] ?: 0L)
            }

        override suspend fun readBytes(path: String): ByteArray? = files[path]
        override suspend fun writeBytes(path: String, bytes: ByteArray) {
            files[path] = bytes
            modified[path] = System.currentTimeMillis()
        }

        override suspend fun deleteFile(path: String) {
            files.remove(path)
            modified.remove(path)
        }

        override suspend fun lastModified(path: String): Long = modified[path] ?: 0L

        override fun close() = Unit
    }

    private class FakeRecords : SyncRecords {
        private val records = ConcurrentHashMap<Pair<String, String>, SyncRecord>()
        private val states = ConcurrentHashMap<String, SyncState>()

        override fun get(vault: String, path: String): SyncRecord? = records[vault to path]
        override fun all(vault: String): Map<String, SyncRecord> =
            records.filterKeys { it.first == vault }.mapKeys { it.key.second }

        override fun put(vault: String, record: SyncRecord) {
            records[vault to record.path] = record
        }

        override fun remove(vault: String, path: String) {
            records.remove(vault to path)
        }

        override fun renameTree(vault: String, oldPath: String, newPath: String) {
            val moved = records.filterKeys {
                it.first == vault && (it.second == oldPath || it.second.startsWith("$oldPath/"))
            }
            for ((key, record) in moved) {
                records.remove(key)
                records[vault to renamePathUnder(record.path, oldPath, newPath)] =
                    record.copy(path = renamePathUnder(record.path, oldPath, newPath))
            }
        }

        override fun removeTree(vault: String, path: String) {
            records.keys
                .filter { it.first == vault && (it.second == path || it.second.startsWith("$path/")) }
                .forEach(records::remove)
        }

        override fun state(vault: String): SyncState? = states[vault]
        override fun saveState(vault: String, state: SyncState) {
            states[vault] = state
        }
    }

    private class FakeProvider : SyncProvider {
        val remote = ConcurrentHashMap<String, ByteArray>()
        val revs = ConcurrentHashMap<String, Int>()
        val history = ConcurrentHashMap<Pair<String, String>, ByteArray>()
        val contentHashes = ConcurrentHashMap<String, String>()
        val serverModified = ConcurrentHashMap<String, Long>()
        val clientModified = ConcurrentHashMap<String, Long>()
        var beforeUpload: ((String, ByteArray, String?) -> Unit)? = null
        val root = "/vault"
        var listCalls = 0
        var latestCursorCalls = 0
        var deltaPayload: RemoteDelta? = null

        private fun key(path: String): String =
            if (path == root) "" else path.removePrefix("$root/")

        override suspend fun accountName(): String = "test"

        override suspend fun ensureFolder(path: String) = Unit

        override suspend fun listFolder(root: String): List<RemoteEntry> {
            listCalls += 1
            return remote.map { (path, bytes) ->
                RemoteEntry(
                    path = path,
                    rev = "rev-${revs[path]}",
                    contentHash = contentHashes[path].orEmpty(),
                    size = bytes.size.toLong(),
                    serverModified = serverModified[path] ?: 0L,
                    clientModified = clientModified[path] ?: 0L,
                )
            }
        }

        override suspend fun latestCursor(root: String): String {
            latestCursorCalls += 1
            return "cursor-0"
        }

        override suspend fun delta(root: String, cursor: String): RemoteDelta? = deltaPayload

        override suspend fun metadata(path: String): RemoteEntry? {
            val relative = key(path)
            val bytes = remote[relative] ?: return null
            return RemoteEntry(
                path = relative,
                rev = "rev-${revs[relative]}",
                contentHash = contentHashes[relative].orEmpty(),
                size = bytes.size.toLong(),
                serverModified = serverModified[relative] ?: 0L,
                clientModified = clientModified[relative] ?: 0L,
            )
        }

        override suspend fun download(path: String): RemoteDownload {
            val relative = key(path)
            val bytes = remote[relative] ?: throw DropboxException(409, "path/not_found")
            return RemoteDownload(
                bytes = bytes,
                rev = "rev-${revs[relative]}",
                contentHash = contentHashes[relative].orEmpty(),
                serverModified = serverModified[relative] ?: 0L,
                clientModified = clientModified[relative] ?: 0L,
            )
        }

        override suspend fun downloadRev(path: String, rev: String): RemoteDownload? {
            val relative = key(path)
            val bytes = history[relative to rev] ?: return null
            return RemoteDownload(bytes = bytes, rev = rev, contentHash = "")
        }

        override suspend fun upload(path: String, bytes: ByteArray, rev: String?): RemoteEntry {
            val relative = key(path)
            beforeUpload?.invoke(relative, bytes, rev)
            val current = revs[relative]
            if (rev != null && rev != "rev-$current") {
                throw DropboxException(409, "conflict")
            }
            val next = (current ?: 0) + 1
            remote[relative] = bytes
            revs[relative] = next
            history[relative to "rev-$next"] = bytes
            return RemoteEntry(
                path = relative,
                rev = "rev-$next",
                contentHash = contentHashes[relative].orEmpty(),
                size = bytes.size.toLong(),
                serverModified = serverModified[relative] ?: 0L,
                clientModified = clientModified[relative] ?: 0L,
            )
        }

        override suspend fun delete(path: String) {
            val relative = key(path)
            remote.remove(relative)
            revs.remove(relative)
        }
    }

    private fun engine(
        repository: FakeRepository,
        records: FakeRecords,
        provider: FakeProvider,
        progress: suspend (SyncProgress) -> Unit = {},
    ) = SyncEngine(repository, "vault", records, provider, log = SyncLog.Noop, progress = progress)

    @Test
    fun progressCountersAreLabelledPerPhase() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "hello".toByteArray()
        val records = FakeRecords().apply {
            put("vault", SyncRecord("note.md", "old", 5, 1L, "rev-1", "", 1L))
        }
        val provider = FakeProvider()
        provider.remote["note.md"] = "hello".toByteArray()
        provider.revs["note.md"] = 1
        val events = mutableListOf<SyncProgress>()
        engine(repository, records, provider) { events += it }.sync("/vault")

        assertTrue(events.none { it.kind == SyncProgressKind.ReadingLocal && it.phase != "Reading local files" })
        assertTrue(events.none { it.kind == SyncProgressKind.Transferring && it.phase != "Syncing cloud files" })
        val reading = events.filter { it.kind == SyncProgressKind.ReadingLocal }
        assertTrue(reading.isNotEmpty())
        assertTrue(reading.all { it.total > 0 })
        val transfers = events.filter { it.kind == SyncProgressKind.Transferring }
        assertTrue(transfers.isNotEmpty())
        assertTrue(transfers.all { it.total > 0 })
    }

    @Test
    fun parallelTransfersUploadEveryFile() = runBlocking {
        val repository = FakeRepository()
        repeat(10) { index ->
            repository.files["note$index.md"] = "body$index".toByteArray()
        }
        val provider = FakeProvider()
        val events = mutableListOf<SyncProgress>()
        val outcome = engine(repository, FakeRecords(), provider) { events += it }.sync("/vault")

        assertEquals(10, outcome.uploaded)
        assertEquals(10, provider.remote.size)
        val counters = events
            .filter { it.kind == SyncProgressKind.Transferring }
            .map { it.done }
        assertEquals(counters.sorted(), counters)
        assertEquals(10, counters.last())
    }

    @Test
    fun newLocalFileIsUploaded() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "hello".toByteArray()
        val provider = FakeProvider()
        val outcome = engine(repository, FakeRecords(), provider).sync("/vault")

        assertEquals(1, outcome.uploaded)
        assertEquals("hello", provider.remote["note.md"]?.toString(Charsets.UTF_8))
    }

    @Test
    fun newRemoteFileIsDownloaded() = runBlocking {
        val provider = FakeProvider()
        provider.remote["note.md"] = "from dropbox".toByteArray()
        provider.revs["note.md"] = 1
        val repository = FakeRepository()
        val outcome = engine(repository, FakeRecords(), provider).sync("/vault")

        assertEquals(1, outcome.downloaded)
        assertEquals("from dropbox", repository.files["note.md"]?.toString(Charsets.UTF_8))
    }

    @Test
    fun localChangeIsPushed() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "one".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")

        repository.files["note.md"] = "two".toByteArray()
        repository.modified["note.md"] = (repository.modified["note.md"] ?: 0L) + 5_000
        val outcome = engine.sync("/vault")

        assertEquals(1, outcome.uploaded)
        assertEquals("two", provider.remote["note.md"]?.toString(Charsets.UTF_8))
    }

    @Test
    fun remoteChangeIsPulled() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "one".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")

        provider.remote["note.md"] = "remote two".toByteArray()
        provider.revs["note.md"] = 2
        val outcome = engine.sync("/vault")

        assertEquals(1, outcome.downloaded)
        assertEquals("remote two", repository.files["note.md"]?.toString(Charsets.UTF_8))
    }

    @Test
    fun bothSidesChangedCreateConflictCopy() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "base".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")

        repository.files["note.md"] = "local edit".toByteArray()
        repository.modified["note.md"] = (repository.modified["note.md"] ?: 0L) + 5_000
        provider.remote["note.md"] = "remote edit".toByteArray()
        provider.revs["note.md"] = 2

        val outcome = engine.sync("/vault")

        assertEquals(1, outcome.conflicts)
        // With a common base revision, three-way merge mirrors the desktop engine:
        // remote wins the conflicting line and the displaced local text is saved in the copy.
        assertEquals("remote edit", repository.files["note.md"]?.toString(Charsets.UTF_8))
        val copy = repository.files.entries.first { it.key.contains("conflict") }
        assertEquals("local edit\n", copy.value.toString(Charsets.UTF_8))
        assertTrue(provider.remote.keys.any { it.contains("conflict") })
        assertEquals("remote edit", provider.remote["note.md"]?.toString(Charsets.UTF_8))
    }

    @Test
    fun localDeletionPropagatesToRemote() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "one".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")

        repository.deleteFile("note.md")
        val outcome = engine.sync("/vault")

        assertEquals(1, outcome.deletedRemote)
        assertTrue(provider.remote.isEmpty())
    }

    @Test
    fun bulkDeletionIsRefused() = runBlocking {
        val repository = FakeRepository()
        repeat(12) { index ->
            repository.files["note$index.md"] = "x".toByteArray()
        }
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")

        repository.files.keys.toList().forEach { repository.deleteFile(it) }

        var aborted = false
        try {
            engine.sync("/vault")
        } catch (_: SyncAbortedException) {
            aborted = true
        }
        assertTrue(aborted)
        assertEquals(12, provider.remote.size)
    }

    @Test
    fun secondPassUsesDeltaInsteadOfListingEverything() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "one".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")
        assertEquals(1, provider.listCalls)
        assertEquals(1, provider.latestCursorCalls)

        provider.remote["note.md"] = "remote two".toByteArray()
        provider.revs["note.md"] = 2
        provider.deltaPayload = RemoteDelta(
            changed = listOf(RemoteEntry("note.md", "rev-2", "", 10)),
            removed = emptyList(),
            cursor = "cursor-1",
        )

        val outcome = engine.sync("/vault")

        assertEquals(1, outcome.downloaded)
        assertEquals("remote two", repository.files["note.md"]?.toString(Charsets.UTF_8))
        assertEquals(1, provider.listCalls)
        assertEquals(1, provider.latestCursorCalls)
    }

    @Test
    fun changedFilterForcesAFullList() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "one".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        engine(repository, records, provider).sync("/vault")
        assertEquals(1, provider.listCalls)

        provider.deltaPayload = RemoteDelta(emptyList(), emptyList(), "cursor-1")
        val filtered = SyncEngine(
            repository,
            "vault",
            records,
            provider,
            filter = SyncFilter(allowImages = false),
        )
        filtered.sync("/vault")

        assertEquals(2, provider.listCalls)
    }

    @Test
    fun deltaFolderRemovalDeletesLocalChildren() = runBlocking {
        val repository = FakeRepository()
        repository.files["Archive/note.md"] = "old".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val engine = engine(repository, records, provider)
        engine.sync("/vault")
        assertEquals(1, repository.files.size)

        provider.deltaPayload = RemoteDelta(
            changed = emptyList(),
            removed = listOf("Archive"),
            cursor = "cursor-1",
        )
        val outcome = engine.sync("/vault")

        assertEquals(1, outcome.deletedLocal)
        assertTrue(repository.files.isEmpty())
    }

    @Test
    fun newerRemoteWinsConflictWhenBaselineMissing() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "old local".toByteArray()
        repository.modified["note.md"] = 1_000L
        val provider = FakeProvider()
        provider.remote["note.md"] = "newer remote".toByteArray()
        provider.revs["note.md"] = 2
        provider.serverModified["note.md"] = 5_000L

        val outcome = engine(repository, FakeRecords(), provider).sync("/vault")

        assertEquals(1, outcome.conflicts)
        assertEquals("newer remote", repository.files["note.md"]?.toString(Charsets.UTF_8))
        assertEquals("newer remote", provider.remote["note.md"]?.toString(Charsets.UTF_8))
        val localCopy = repository.files.entries.first { it.key.contains("conflict") }
        assertEquals("old local", localCopy.value.toString(Charsets.UTF_8))
        assertEquals("old local", provider.remote[localCopy.key]?.toString(Charsets.UTF_8))
    }

    @Test
    fun emptyLocalDoesNotOverwriteNonEmptyRemoteOnConflict() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = ByteArray(0)
        repository.modified["note.md"] = 9_000L
        val provider = FakeProvider()
        provider.remote["note.md"] = "important text".toByteArray()
        provider.revs["note.md"] = 3
        provider.serverModified["note.md"] = 1_000L

        val outcome = engine(repository, FakeRecords(), provider).sync("/vault")

        assertEquals(1, outcome.conflicts)
        assertEquals("important text", repository.files["note.md"]?.toString(Charsets.UTF_8))
        assertEquals("important text", provider.remote["note.md"]?.toString(Charsets.UTF_8))
        val emptyCopy = repository.files.entries.first { it.key.contains("conflict") }
        assertEquals(0, emptyCopy.value.size)
    }

    @Test
    fun uploadConflictWithIdenticalBytesDoesNotCreateCopy() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "same".toByteArray()
        repository.modified["note.md"] = 1_000L
        val records = FakeRecords()
        val provider = FakeProvider()
        val eng = engine(repository, records, provider)
        eng.sync("/vault")

        repository.files["note.md"] = "updated".toByteArray()
        repository.modified["note.md"] = 2_000L
        var simulated = false
        provider.beforeUpload = { path, bytes, _ ->
            if (!simulated && path == "note.md") {
                simulated = true
                provider.remote[path] = bytes
                provider.revs[path] = 2
            }
        }

        val outcome = eng.sync("/vault")

        assertEquals(0, outcome.conflicts)
        assertTrue(repository.files.keys.none { it.contains("conflict") })
        assertTrue(provider.remote.keys.none { it.contains("conflict") })
        assertEquals("rev-2", records.get("vault", "note.md")?.remoteRev)
    }

    @Test
    fun remoteRevChangeWithSameContentHashIsNoop() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "unchanged".toByteArray()
        repository.modified["note.md"] = 1_000L
        val records = FakeRecords().apply {
            put(
                "vault",
                SyncRecord(
                    path = "note.md",
                    localHash = "ignored",
                    localSize = 9L,
                    localModified = 1_000L,
                    remoteRev = "rev-1",
                    remoteHash = "hash-same",
                    updatedAt = 1_000L,
                ),
            )
        }
        val provider = FakeProvider()
        provider.remote["note.md"] = "unchanged".toByteArray()
        provider.revs["note.md"] = 2
        provider.contentHashes["note.md"] = "hash-same"

        val outcome = engine(repository, records, provider).sync("/vault")

        assertEquals(0, outcome.downloaded)
        assertEquals(0, outcome.conflicts)
        assertEquals(0, outcome.uploaded)
    }

    @Test
    fun downloadRecordsActualRepositoryLastModified() = runBlocking {
        val repository = FakeRepository()
        val provider = FakeProvider()
        provider.remote["note.md"] = "from remote".toByteArray()
        provider.revs["note.md"] = 1
        val records = FakeRecords()

        engine(repository, records, provider).sync("/vault")

        val actualModified = repository.modified["note.md"]
        assertEquals(actualModified, records.get("vault", "note.md")?.localModified)
    }

    @Test
    fun deltaRecreatedFileUnderRemovedFolderIsDownloadedAndOldChildDeleted() = runBlocking {
        val repository = FakeRepository()
        repository.files["Archive/old.md"] = "old".toByteArray()
        val records = FakeRecords()
        val provider = FakeProvider()
        val eng = engine(repository, records, provider)
        eng.sync("/vault")

        provider.remote.remove("Archive/old.md")
        provider.revs.remove("Archive/old.md")
        provider.remote["Archive/new.md"] = "recreated".toByteArray()
        provider.revs["Archive/new.md"] = 1
        provider.deltaPayload = RemoteDelta(
            changed = listOf(RemoteEntry("Archive/new.md", "rev-1", "", 9)),
            removed = listOf("Archive"),
            cursor = "cursor-1",
        )

        val outcome = eng.sync("/vault")

        assertEquals(1, outcome.deletedLocal)
        assertEquals(1, outcome.downloaded)
        assertEquals("recreated", repository.files["Archive/new.md"]?.toString(Charsets.UTF_8))
        assertTrue(!repository.files.containsKey("Archive/old.md"))
    }

    @Test
    fun dailyNoteAppendsOnBothSidesMergeCleanlyWithoutConflictCopy() = runBlocking {
        val repository = FakeRepository()
        repository.files["Календарь/25-12-2026.md"] = "# Утро\nбаза\n".toByteArray()
        repository.modified["Календарь/25-12-2026.md"] = 1_000L
        val records = FakeRecords()
        val provider = FakeProvider()
        val eng = engine(repository, records, provider)
        eng.sync("/vault")

        repository.files["Календарь/25-12-2026.md"] = "# Утро\nбаза\n\n## 12:55\nтелефон\n".toByteArray()
        repository.modified["Календарь/25-12-2026.md"] = 2_000L
        provider.remote["Календарь/25-12-2026.md"] = "# Утро\nбаза\n\n## 13:29\nдесктоп\n".toByteArray()
        provider.revs["Календарь/25-12-2026.md"] = 2
        provider.history["Календарь/25-12-2026.md" to "rev-2"] = provider.remote["Календарь/25-12-2026.md"]!!

        val outcome = eng.sync("/vault")

        assertEquals(0, outcome.conflicts)
        assertEquals(1, outcome.uploaded)
        assertTrue(repository.files.keys.none { it.contains("conflict") })
        assertTrue(provider.remote.keys.none { it.contains("conflict") })
        val merged = repository.files["Календарь/25-12-2026.md"]!!.toString(Charsets.UTF_8)
        assertTrue(merged.contains("телефон"))
        assertTrue(merged.contains("десктоп"))
        assertEquals(merged, provider.remote["Календарь/25-12-2026.md"]!!.toString(Charsets.UTF_8))
    }

    @Test
    fun overlappingSameLineEditKeepsRemoteAndPreservesDisplacedLine() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "один\nдва\nтри\n".toByteArray()
        repository.modified["note.md"] = 1_000L
        val records = FakeRecords()
        val provider = FakeProvider()
        val eng = engine(repository, records, provider)
        eng.sync("/vault")

        repository.files["note.md"] = "один\nдва с телефона\nтри\n".toByteArray()
        repository.modified["note.md"] = 2_000L
        provider.remote["note.md"] = "один\nдва с десктопа\nтри\n".toByteArray()
        provider.revs["note.md"] = 2
        provider.history["note.md" to "rev-2"] = provider.remote["note.md"]!!

        val outcome = eng.sync("/vault")

        assertEquals(1, outcome.conflicts)
        assertEquals("один\nдва с десктопа\nтри\n", repository.files["note.md"]!!.toString(Charsets.UTF_8))
        assertEquals("один\nдва с десктопа\nтри\n", provider.remote["note.md"]!!.toString(Charsets.UTF_8))
        val copy = repository.files.entries.first { it.key.contains("conflict") }
        assertTrue(copy.value.toString(Charsets.UTF_8).contains("два с телефона"))
    }

    @Test
    fun conflictCopyIncludesSanitizedDeviceLabel() = runBlocking {
        val repository = FakeRepository()
        repository.files["note.md"] = "local".toByteArray()
        val provider = FakeProvider()
        provider.remote["note.md"] = "remote".toByteArray()
        provider.revs["note.md"] = 1
        val eng = SyncEngine(
            repository,
            "vault",
            FakeRecords(),
            provider,
            log = SyncLog.Noop,
            deviceLabel = "Redmi/Note:12",
        )

        val outcome = eng.sync("/vault")

        assertEquals(1, outcome.conflicts)
        val copyPath = repository.files.keys.first { it.contains("conflict") }
        assertTrue("expected sanitized device label in $copyPath", copyPath.contains("Redmi Note 12"))
    }
}
