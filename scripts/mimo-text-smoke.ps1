param(
    [string]$BaseUrl = "https://api.xiaomimimo.com/v1",
    [string]$Model = "mimo-v2.5",
    [int]$MaxTokens = 512,
    [switch]$CancelStreamAfterFirstText
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Net.Http
$apiKey = $env:YOU_AI_MIMO_API_KEY
if ([string]::IsNullOrWhiteSpace($apiKey)) {
    throw "Set YOU_AI_MIMO_API_KEY for this process before running the smoke test."
}

$endpoint = "$($BaseUrl.TrimEnd('/'))/chat/completions"
$headers = @{ "api-key" = $apiKey }
$payload = @{
    model = $Model
    messages = @(@{ role = "user"; content = "Reply with exactly: PONG" })
    max_tokens = $MaxTokens
    temperature = 0
}

function New-RequestContent([hashtable]$Body) {
    $json = $Body | ConvertTo-Json -Depth 6 -Compress
    return [System.Net.Http.StringContent]::new($json, [System.Text.Encoding]::UTF8, "application/json")
}

function Get-UsageSummary($Response) {
    if ($null -eq $Response.usage) { return $null }
    return [ordered]@{
        promptTokens = $Response.usage.prompt_tokens
        completionTokens = $Response.usage.completion_tokens
        totalTokens = $Response.usage.total_tokens
    }
}

function Get-NonEmptyStringLengths($Value) {
    $summary = [ordered]@{}
    if ($null -eq $Value) { return $summary }
    foreach ($property in $Value.PSObject.Properties) {
        if ($property.Value -is [string] -and -not [string]::IsNullOrEmpty($property.Value)) {
            $summary[$property.Name] = $property.Value.Length
        }
    }
    return $summary
}

$client = [System.Net.Http.HttpClient]::new()
$client.Timeout = [TimeSpan]::FromSeconds(30)

try {
    $nonStreamWatch = [System.Diagnostics.Stopwatch]::StartNew()
    $nonStreamRequest = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Post, $endpoint)
    foreach ($header in $headers.GetEnumerator()) {
        [void]$nonStreamRequest.Headers.TryAddWithoutValidation($header.Key, [string]$header.Value)
    }
    $nonStreamRequest.Content = New-RequestContent $payload
    $nonStreamResponse = $client.SendAsync($nonStreamRequest).GetAwaiter().GetResult()
    $nonStreamBody = $nonStreamResponse.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    $nonStreamWatch.Stop()
    if (-not $nonStreamResponse.IsSuccessStatusCode) {
        throw "Non-stream request failed with HTTP $([int]$nonStreamResponse.StatusCode)."
    }
    $nonStreamJson = $nonStreamBody | ConvertFrom-Json

    $streamPayload = $payload.Clone()
    $streamPayload.stream = $true
    $streamRequest = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Post, $endpoint)
    foreach ($header in $headers.GetEnumerator()) {
        [void]$streamRequest.Headers.TryAddWithoutValidation($header.Key, [string]$header.Value)
    }
    $streamRequest.Content = New-RequestContent $streamPayload

    $streamWatch = [System.Diagnostics.Stopwatch]::StartNew()
    $streamResponse = $client.SendAsync($streamRequest, [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
    if (-not $streamResponse.IsSuccessStatusCode) {
        throw "Stream request failed with HTTP $([int]$streamResponse.StatusCode)."
    }

    $reader = [System.IO.StreamReader]::new($streamResponse.Content.ReadAsStreamAsync().GetAwaiter().GetResult())
    $firstGeneratedTextMs = $null
    $deltaFields = @{}
    $streamCompleted = $false
    $streamCancelledClientSide = $false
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
            $delta = $event.choices[0].delta
            foreach ($property in $delta.PSObject.Properties) {
                if ($property.Value -is [string] -and -not [string]::IsNullOrEmpty($property.Value)) {
                    if (-not $deltaFields.ContainsKey($property.Name)) { $deltaFields[$property.Name] = 0 }
                    $deltaFields[$property.Name]++
                    if ($property.Name -in @("reasoning_content", "content")) {
                        if ($null -eq $firstGeneratedTextMs) { $firstGeneratedTextMs = $streamWatch.ElapsedMilliseconds }
                        if ($CancelStreamAfterFirstText) {
                            $streamCancelledClientSide = $true
                            break
                        }
                    }
                }
            }
            if ($streamCancelledClientSide) { break }
        } catch {
            # Some SSE frames contain metadata only; they are not a protocol failure.
        }
    }
    $streamWatch.Stop()
    $reader.Dispose()
    $streamResponse.Dispose()

    [pscustomobject]@{
        model = $Model
        nonStreamHttpStatus = [int]$nonStreamResponse.StatusCode
        nonStreamLatencyMs = $nonStreamWatch.ElapsedMilliseconds
        nonStreamMessageFields = Get-NonEmptyStringLengths $nonStreamJson.choices[0].message
        usage = Get-UsageSummary $nonStreamJson
        streamHttpStatus = [int]$streamResponse.StatusCode
        streamFirstGeneratedTextMs = $firstGeneratedTextMs
        streamCompleted = $streamCompleted
        streamCancelledClientSide = $streamCancelledClientSide
        streamDeltaFields = $deltaFields
        streamLatencyMs = $streamWatch.ElapsedMilliseconds
    } | ConvertTo-Json -Depth 4
}
finally {
    $client.Dispose()
}
