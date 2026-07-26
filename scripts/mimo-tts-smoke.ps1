param(
    [string]$BaseUrl = "https://api.xiaomimimo.com/v1",
    [string]$Model = "mimo-v2.5-tts",
    [string]$Voice = "冰糖",
    [string]$Text = "你好，这是一次简短的语音合成连通性测试。",
    [switch]$TestStream,
    [switch]$CancelStreamAfterFirstAudio
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Net.Http

$apiKey = $env:YOU_AI_MIMO_API_KEY
if ([string]::IsNullOrWhiteSpace($apiKey)) {
    throw "Set YOU_AI_MIMO_API_KEY for this process before running the smoke test."
}

function Get-UsageSummary($response) {
    if ($null -eq $response.usage) { return $null }
    return [ordered]@{
        promptTokens = $response.usage.prompt_tokens
        completionTokens = $response.usage.completion_tokens
        totalTokens = $response.usage.total_tokens
    }
}

function Get-AudioCandidate($response) {
    $candidates = @(
        [pscustomobject]@{ path = "audio"; value = $response.audio }
    )
    $choiceIndex = 0
    foreach ($choice in @($response.choices)) {
        if ($null -ne $choice) {
            $candidates += [pscustomobject]@{ path = "choices[$choiceIndex].message.audio"; value = $choice.message.audio }
            $candidates += [pscustomobject]@{ path = "choices[$choiceIndex].audio"; value = $choice.audio }
        }
        $choiceIndex++
    }

    foreach ($candidate in $candidates) {
        $value = $candidate.value
        $encoded = ""
        if ($value -is [string]) {
            $encoded = $value
        } elseif ($null -ne $value) {
            foreach ($field in @("data", "audio", "content")) {
                $fieldValue = $value.$field
                if (-not [string]::IsNullOrWhiteSpace([string]$fieldValue)) {
                    $encoded = [string]$fieldValue
                    break
                }
            }
        }
        if (-not [string]::IsNullOrWhiteSpace($encoded)) {
            return [pscustomobject]@{ path = $candidate.path; encoded = $encoded }
        }
    }
    return $null
}

function Get-AudioContainer([byte[]]$bytes) {
    if ($bytes.Length -ge 12 -and [Text.Encoding]::ASCII.GetString($bytes, 0, 4) -eq "RIFF" -and [Text.Encoding]::ASCII.GetString($bytes, 8, 4) -eq "WAVE") { return "wav" }
    if ($bytes.Length -ge 4 -and [Text.Encoding]::ASCII.GetString($bytes, 0, 4) -eq "OggS") { return "ogg" }
    if ($bytes.Length -ge 3 -and [Text.Encoding]::ASCII.GetString($bytes, 0, 3) -eq "ID3") { return "mp3" }
    if ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFF -and ($bytes[1] -band 0xE0) -eq 0xE0) { return "mp3" }
    return "unknown"
}

function New-MimoRequest([string]$endpoint, [string]$apiKey, $payload) {
    $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Post, $endpoint)
    [void]$request.Headers.TryAddWithoutValidation("api-key", $apiKey)
    $json = $payload | ConvertTo-Json -Depth 6 -Compress
    $request.Content = [System.Net.Http.StringContent]::new($json, [System.Text.Encoding]::UTF8, "application/json")
    return $request
}

$endpoint = "$($BaseUrl.TrimEnd('/'))/chat/completions"
$payload = [ordered]@{
    model = $Model
    messages = @(@{ role = "assistant"; content = $Text })
    audio = @{ format = "wav"; voice = $Voice }
    stream = $false
}

$client = [System.Net.Http.HttpClient]::new()
$client.Timeout = [TimeSpan]::FromSeconds(60)

try {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $request = New-MimoRequest $endpoint $apiKey $payload
    $response = $client.SendAsync($request).GetAwaiter().GetResult()
    $body = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    $watch.Stop()
    if (-not $response.IsSuccessStatusCode) {
        throw "TTS request failed with HTTP $([int]$response.StatusCode)."
    }

    $responseJson = $body | ConvertFrom-Json
    $candidate = Get-AudioCandidate $responseJson
    if ($null -eq $candidate) {
        throw "TTS request returned HTTP 200 without an audio field."
    }
    $encoded = $candidate.encoded
    if ($encoded.StartsWith("data:")) {
        $encoded = $encoded.Substring($encoded.IndexOf(",") + 1)
    }
    $bytes = [Convert]::FromBase64String($encoded)
    $container = Get-AudioContainer $bytes

    $nonStreamSummary = [pscustomobject]@{
        model = $Model
        voice = $Voice
        httpStatus = [int]$response.StatusCode
        latencyMs = $watch.ElapsedMilliseconds
        audioResponsePath = $candidate.path
        audioByteLength = $bytes.Length
        detectedContainer = $container
        audioValidationPassed = $bytes.Length -gt 44 -and $container -eq "wav"
        usage = Get-UsageSummary $responseJson
    }

    $streamSummary = $null
    if ($TestStream -or $CancelStreamAfterFirstAudio) {
        $streamPayload = [ordered]@{
            model = $Model
            messages = @(@{ role = "assistant"; content = $Text })
            audio = @{ format = "pcm16"; voice = $Voice }
            stream = $true
        }
        $streamRequest = New-MimoRequest $endpoint $apiKey $streamPayload
        $streamWatch = [System.Diagnostics.Stopwatch]::StartNew()
        $streamResponse = $client.SendAsync($streamRequest, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
        $streamStatus = [int]$streamResponse.StatusCode
        if (-not $streamResponse.IsSuccessStatusCode) {
            $streamResponse.Dispose()
            throw "TTS stream request failed with HTTP $streamStatus."
        }

        $reader = [System.IO.StreamReader]::new($streamResponse.Content.ReadAsStreamAsync().GetAwaiter().GetResult())
        $firstAudioMs = $null
        $audioEventCount = 0
        $audioEncodedCharacters = 0
        $deltaFields = @{}
        $streamCompleted = $false
        $streamCancelledClientSide = $false
        try {
            while (-not $reader.EndOfStream) {
                $line = $reader.ReadLine()
                if (-not $line.StartsWith("data: ")) { continue }
                $eventData = $line.Substring(6)
                if ($eventData -eq "[DONE]") {
                    $streamCompleted = $true
                    break
                }
                try {
                    $event = $eventData | ConvertFrom-Json
                    $choice = @($event.choices)[0]
                    $delta = $choice.delta
                    if ($null -ne $delta) {
                        foreach ($property in $delta.PSObject.Properties) {
                            if ($null -ne $property.Value) {
                                if (-not $deltaFields.ContainsKey($property.Name)) { $deltaFields[$property.Name] = 0 }
                                $deltaFields[$property.Name]++
                            }
                        }
                    }
                    $audioCandidate = Get-AudioCandidate ([pscustomobject]@{
                        audio = $event.audio
                        choices = @([pscustomobject]@{ message = $delta; audio = $choice.audio })
                    })
                    if ($null -ne $audioCandidate) {
                        $audioEventCount++
                        $audioEncodedCharacters += $audioCandidate.encoded.Length
                        if ($null -eq $firstAudioMs) { $firstAudioMs = $streamWatch.ElapsedMilliseconds }
                        if ($CancelStreamAfterFirstAudio) {
                            $streamCancelledClientSide = $true
                            break
                        }
                    }
                } catch {
                    # Metadata-only SSE frames do not carry synthesis audio.
                }
            }
        }
        finally {
            $streamWatch.Stop()
            $reader.Dispose()
            $streamResponse.Dispose()
        }
        $streamSummary = [pscustomobject]@{
            httpStatus = $streamStatus
            audioFormat = "pcm16"
            firstAudioMs = $firstAudioMs
            audioEventCount = $audioEventCount
            audioEncodedCharacters = $audioEncodedCharacters
            streamCompleted = $streamCompleted
            streamCancelledClientSide = $streamCancelledClientSide
            deltaFields = $deltaFields
            latencyMs = $streamWatch.ElapsedMilliseconds
        }
    }

    [pscustomobject]@{
        nonStream = $nonStreamSummary
        stream = $streamSummary
    } | ConvertTo-Json -Depth 6
}
finally {
    $client.Dispose()
}
