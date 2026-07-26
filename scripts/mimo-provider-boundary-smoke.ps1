param(
    [string]$BaseUrl = "https://api.xiaomimimo.com/v1",
    [string]$InvalidModel = "you-ai-invalid-model"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Net.Http

$apiKey = $env:YOU_AI_MIMO_API_KEY
if ([string]::IsNullOrWhiteSpace($apiKey)) {
    throw "Set YOU_AI_MIMO_API_KEY for this process before running the smoke test."
}

function Get-HeaderSummary($response) {
    $headers = @{}
    foreach ($header in $response.Headers) {
        $headers[$header.Key.ToLowerInvariant()] = @($header.Value)
    }
    foreach ($header in $response.Content.Headers) {
        $headers[$header.Key.ToLowerInvariant()] = @($header.Value)
    }

    $rateLimitHeaders = @($headers.Keys | Where-Object { $_ -match "rate|retry-after" } | Sort-Object)
    $requestIdHeaders = @($headers.Keys | Where-Object { $_ -match "request.*id|trace.*id" } | Sort-Object)
    return [pscustomobject]@{
        rateLimitHeaderNames = $rateLimitHeaders
        retryAfterPresent = $headers.ContainsKey("retry-after")
        requestIdHeaderNames = $requestIdHeaders
    }
}

function New-MimoRequest([string]$method, [string]$url, [string]$apiKey, $payload = $null) {
    $request = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::$method, $url)
    [void]$request.Headers.TryAddWithoutValidation("api-key", $apiKey)
    if ($null -ne $payload) {
        $json = $payload | ConvertTo-Json -Depth 6 -Compress
        $request.Content = [System.Net.Http.StringContent]::new($json, [System.Text.Encoding]::UTF8, "application/json")
    }
    return $request
}

function Get-ErrorShape([string]$body) {
    try {
        $json = $body | ConvertFrom-Json
    } catch {
        return [pscustomobject]@{ isJson = $false; rootFields = @(); errorFields = @(); errorMessageLength = 0 }
    }

    $rootFields = @($json.PSObject.Properties.Name | Sort-Object)
    $error = $json.error
    $errorFields = if ($null -ne $error) { @($error.PSObject.Properties.Name | Sort-Object) } else { @() }
    $messageLength = if ($null -ne $error -and $error.message -is [string]) { $error.message.Length } else { 0 }
    return [pscustomobject]@{
        isJson = $true
        rootFields = $rootFields
        errorFields = $errorFields
        errorMessageLength = $messageLength
    }
}

$base = $BaseUrl.TrimEnd('/')
$client = [System.Net.Http.HttpClient]::new()
$client.Timeout = [TimeSpan]::FromSeconds(30)

try {
    $modelsResponse = $client.SendAsync((New-MimoRequest "Get" "$base/models" $apiKey)).GetAwaiter().GetResult()
    $modelsHeaders = Get-HeaderSummary $modelsResponse
    $modelsResponse.Dispose()

    $invalidPayload = [ordered]@{
        model = $InvalidModel
        messages = @(@{ role = "user"; content = "ping" })
        max_tokens = 16
    }
    $invalidResponse = $client.SendAsync((New-MimoRequest "Post" "$base/chat/completions" $apiKey $invalidPayload)).GetAwaiter().GetResult()
    $invalidBody = $invalidResponse.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    $invalidHeaders = Get-HeaderSummary $invalidResponse
    $invalidShape = Get-ErrorShape $invalidBody

    [pscustomobject]@{
        modelListHttpStatus = [int]$modelsResponse.StatusCode
        modelListHeaders = $modelsHeaders
        invalidModelHttpStatus = [int]$invalidResponse.StatusCode
        invalidModelHeaders = $invalidHeaders
        invalidModelErrorShape = $invalidShape
        unexpectedInvalidModelSuccess = $invalidResponse.IsSuccessStatusCode
    } | ConvertTo-Json -Depth 6

    $invalidResponse.Dispose()
}
finally {
    $client.Dispose()
}
