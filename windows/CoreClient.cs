using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text;
using System.Text.Json;

namespace MacClean;

public sealed record CoreResponse(string Op, string Message, JsonElement? Data);

public sealed class CoreClient : IDisposable
{
    private readonly object _gate = new();
    private Process? _process;
    private StreamWriter? _stdin;
    private int _nextReqId = 1;
    private readonly ConcurrentDictionary<string, TaskCompletionSource<CoreResponse>> _pending = new();
    private readonly ConcurrentDictionary<string, Action<JsonElement>> _progress = new();

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true
    };

    public static string? LocateCoreExecutable()
    {
        var baseDir = AppContext.BaseDirectory;
        var sibling = Path.Combine(baseDir, "macclean-core.exe");
        if (File.Exists(sibling))
        {
            return sibling;
        }

        var cwd = Directory.GetCurrentDirectory();
        foreach (var rel in new[] { @"target\macclean-core.exe", @"..\target\macclean-core.exe", @"target\release\macclean-core.exe" })
        {
            var candidate = Path.GetFullPath(Path.Combine(cwd, rel));
            if (File.Exists(candidate))
            {
                return candidate;
            }
        }
        return null;
    }

    public async Task<CoreResponse> CallAsync(
        string op,
        Dictionary<string, object?>? parameters = null,
        Action<JsonElement>? onProgress = null)
    {
        EnsureStarted();

        var reqId = $"req-{Interlocked.Increment(ref _nextReqId)}";
        var payload = parameters is null
            ? new Dictionary<string, object?>()
            : new Dictionary<string, object?>(parameters);
        payload["op"] = op;
        payload["reqId"] = reqId;

        var tcs = new TaskCompletionSource<CoreResponse>(TaskCreationOptions.RunContinuationsAsynchronously);
        _pending[reqId] = tcs;
        if (onProgress is not null)
        {
            _progress[reqId] = onProgress;
        }

        try
        {
            var json = JsonSerializer.Serialize(payload, JsonOptions);
            lock (_gate)
            {
                if (_stdin is null || _process is null || _process.HasExited)
                {
                    throw new InvalidOperationException("Core worker is not running.");
                }
                _stdin.WriteLine(json);
                _stdin.Flush();
            }
        }
        catch (Exception ex)
        {
            _pending.TryRemove(reqId, out _);
            _progress.TryRemove(reqId, out _);
            tcs.TrySetException(ex);
        }

        return await tcs.Task.ConfigureAwait(false);
    }

    public async Task<(T Data, string Message)> CallDecodedAsync<T>(
        string op,
        Dictionary<string, object?>? parameters = null,
        Action<JsonElement>? onProgress = null)
    {
        var resp = await CallAsync(op, parameters, onProgress).ConfigureAwait(false);
        if (resp.Data is null || resp.Data.Value.ValueKind == JsonValueKind.Null)
        {
            throw new InvalidOperationException($"Core worker returned no data for {op}.");
        }
        var decoded = resp.Data.Value.Deserialize<T>(JsonOptions)
            ?? throw new InvalidOperationException($"Failed to decode response for {op}.");
        return (decoded, resp.Message);
    }

    private void EnsureStarted()
    {
        lock (_gate)
        {
            if (_process is not null && !_process.HasExited)
            {
                return;
            }

            var corePath = LocateCoreExecutable()
                ?? throw new FileNotFoundException("Could not locate macclean-core.exe helper binary.");

            var psi = new ProcessStartInfo
            {
                FileName = corePath,
                Arguments = "--worker",
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardInput = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                StandardInputEncoding = new UTF8Encoding(false),
                StandardOutputEncoding = Encoding.UTF8,
                StandardErrorEncoding = Encoding.UTF8
            };

            var proc = Process.Start(psi)
                ?? throw new InvalidOperationException("Failed to start macclean-core.exe.");

            _process = proc;
            _stdin = proc.StandardInput;

            _ = Task.Run(() => ReadStdoutLoop(proc));
            _ = Task.Run(() => DrainStderrLoop(proc));
        }
    }

    private void ReadStdoutLoop(Process proc)
    {
        try
        {
            while (proc.StandardOutput.ReadLine() is { } line)
            {
                if (string.IsNullOrWhiteSpace(line)) continue;
                HandleLine(line);
            }
        }
        catch
        {
            // Worker stream closed.
        }
        finally
        {
            FailAllPending("Background core worker exited unexpectedly.");
        }
    }

    private static void DrainStderrLoop(Process proc)
    {
        try
        {
            while (proc.StandardError.ReadLine() is not null)
            {
            }
        }
        catch
        {
        }
    }

    private void HandleLine(string line)
    {
        try
        {
            using var doc = JsonDocument.Parse(line);
            var root = doc.RootElement;
            var kind = root.TryGetProperty("kind", out var kEl) ? kEl.GetString() ?? "" : "";
            var op = root.TryGetProperty("op", out var opEl) ? opEl.GetString() ?? "" : "";
            var reqId = root.TryGetProperty("reqId", out var idEl) ? idEl.GetString() ?? "" : "";

            if (kind == "progress")
            {
                if (_progress.TryGetValue(reqId, out var handler)
                    && root.TryGetProperty("data", out var dataEl))
                {
                    handler(dataEl.Clone());
                }
                return;
            }

            if (!_pending.TryRemove(reqId, out var tcs))
            {
                return;
            }
            _progress.TryRemove(reqId, out _);

            if (kind == "err")
            {
                var err = root.TryGetProperty("error", out var errEl)
                    ? errEl.GetString() ?? $"Operation {op} failed."
                    : $"Operation {op} failed.";
                tcs.TrySetException(new InvalidOperationException(err));
                return;
            }

            var message = root.TryGetProperty("message", out var msgEl) ? msgEl.GetString() ?? "" : "";
            JsonElement? data = root.TryGetProperty("data", out var dEl) ? dEl.Clone() : null;
            tcs.TrySetResult(new CoreResponse(op, message, data));
        }
        catch
        {
        }
    }

    private void FailAllPending(string reason)
    {
        foreach (var kv in _pending.ToArray())
        {
            if (_pending.TryRemove(kv.Key, out var tcs))
            {
                _progress.TryRemove(kv.Key, out _);
                tcs.TrySetException(new InvalidOperationException(reason));
            }
        }
    }

    public void Dispose()
    {
        lock (_gate)
        {
            try
            {
                _stdin?.Dispose();
                if (_process is not null && !_process.HasExited)
                {
                    _process.Kill(entireProcessTree: true);
                }
                _process?.Dispose();
            }
            catch
            {
            }
            finally
            {
                _stdin = null;
                _process = null;
            }
        }
        FailAllPending("Core worker stopped.");
    }
}
