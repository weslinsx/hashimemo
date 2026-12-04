package com.wlx.hashimemo.sync

import okhttp3.Credentials
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

open class WebDavException(
    val code: Int,
    val path: String,
    message: String,
) : IOException(message)

class UnauthorizedException(path: String) : WebDavException(401, path, "unauthorized")

class WebDavClient(
    baseUrl: String,
    username: String,
    token: String,
    private val client: OkHttpClient = defaultClient(),
    private val sleep: (Long) -> Unit = { Thread.sleep(it) },
) : RemoteStore {
    private val base: HttpUrl = (if (baseUrl.endsWith("/")) baseUrl else "$baseUrl/").toHttpUrl()
    private val authorization = Credentials.basic(username, token)
    private val retryDelays = longArrayOf(2_000L, 8_000L, 30_000L)

    override fun propfind(path: String, depth: Int): List<DavEntry> {
        val body = """<?xml version="1.0" encoding="utf-8"?>
            <d:propfind xmlns:d="DAV:">
              <d:prop>
                <d:getetag/>
                <d:getcontentlength/>
                <d:getlastmodified/>
                <d:resourcetype/>
              </d:prop>
            </d:propfind>""".trimIndent()
        val request = { Request.Builder()
            .url(url(path))
            .header("Authorization", authorization)
            .header("Depth", depth.toString())
            .header("Content-Type", "application/xml; charset=utf-8")
            .method("PROPFIND", body.toRequestBody(XML))
            .build() }
        return execute(request) { response ->
            if (response.code != 207 && response.code != 200) {
                throw WebDavException(response.code, path, "propfind failed")
            }
            MultistatusParser.parse(response.body?.string().orEmpty())
        }
    }

    override fun head(path: String): DavEntry? {
        val request = { Request.Builder()
            .url(url(path))
            .header("Authorization", authorization)
            .head()
            .build() }
        return execute(request) { response ->
            if (response.code == 404) return@execute null
            if (response.code !in 200..299) {
                throw WebDavException(response.code, path, "head failed")
            }
            DavEntry(
                href = path.trimStart('/'),
                etag = response.header("ETag"),
                size = response.header("Content-Length")?.toLongOrNull(),
                isDirectory = false,
                lastModified = response.header("Last-Modified"),
            )
        }
    }

    override fun stat(path: String): DavEntry? {
        val entry = try {
            propfind(path, 0).firstOrNull()
        } catch (e: WebDavException) {
            if (e.code == 404) return null
            throw e
        } ?: return null
        if (entry.isDirectory || entry.etag != null) return entry
        return head(path) ?: entry
    }

    override fun get(path: String): ByteArray {
        val request = { Request.Builder()
            .url(url(path))
            .header("Authorization", authorization)
            .get()
            .build() }
        return execute(request) { response ->
            if (response.code != 200) {
                throw WebDavException(response.code, path, "get failed")
            }
            response.body?.bytes() ?: ByteArray(0)
        }
    }

    override fun put(path: String, bytes: ByteArray): String? {
        val request = { Request.Builder()
            .url(url(path))
            .header("Authorization", authorization)
            .put(bytes.toRequestBody(MARKDOWN.toMediaType()))
            .build() }
        return execute(request) { response ->
            if (response.code !in 200..299) {
                throw WebDavException(response.code, path, "put failed")
            }
            response.header("ETag")
        }
    }

    override fun delete(path: String) {
        val request = { Request.Builder()
            .url(url(path))
            .header("Authorization", authorization)
            .delete()
            .build() }
        execute(request) { response ->
            if (response.code !in 200..299 && response.code != 404) {
                throw WebDavException(response.code, path, "delete failed")
            }
            Unit
        }
    }

    override fun mkcol(path: String) {
        val request = { Request.Builder()
            .url(url(path))
            .header("Authorization", authorization)
            .method("MKCOL", null)
            .build() }
        execute(request) { response ->
            if (response.code !in 200..299 && response.code != 405) {
                throw WebDavException(response.code, path, "mkcol failed")
            }
            Unit
        }
    }

    private fun <T> execute(factory: () -> Request, read: (Response) -> T): T {
        var attempt = 0
        while (true) {
            try {
                val response = client.newCall(factory()).execute()
                response.use {
                    if (response.code == 401) throw UnauthorizedException(response.request.url.encodedPath)
                    if (response.code >= 500 && attempt < retryDelays.size) {
                        sleep(retryDelays[attempt])
                        attempt++
                        return@use null
                    }
                    return read(response)
                } ?: continue
            } catch (e: UnauthorizedException) {
                throw e
            } catch (e: WebDavException) {
                throw e
            } catch (e: IOException) {
                if (attempt >= retryDelays.size) throw e
                sleep(retryDelays[attempt])
                attempt++
            }
        }
    }

    private fun url(path: String): HttpUrl {
        val clean = path.trim().trimStart('/')
        return if (clean.isEmpty()) base else base.newBuilder().addPathSegments(clean).build()
    }

    companion object {
        private val XML = "application/xml; charset=utf-8".toMediaType()
        private const val MARKDOWN = "text/markdown; charset=utf-8"

        fun defaultClient(): OkHttpClient = OkHttpClient.Builder()
            .connectTimeout(30, TimeUnit.SECONDS)
            .readTimeout(60, TimeUnit.SECONDS)
            .writeTimeout(60, TimeUnit.SECONDS)
            .retryOnConnectionFailure(false)
            .build()
    }
}
